"""Smart detection of fullscreen windows (games, F11 browsers, video players) on a monitor."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import os

user32 = ctypes.windll.user32
dwmapi = ctypes.windll.dwmapi
shell32 = ctypes.windll.shell32

MONITOR_DEFAULTTONEAREST = 2
GA_ROOT = 2
DWMWA_EXTENDED_FRAME_BOUNDS = 9
DWMWA_CLOAKED = 14
QUNS_RUNNING_D3D_FULL_SCREEN = 3
QUNS_PRESENTATION_MODE = 4

IGNORED_CLASSES = {
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TaskListThumbnailWnd",
}
OWN_PID = os.getpid()


class MONITORINFO(ctypes.Structure):
    _fields_ = [
        ("cbSize", wintypes.DWORD),
        ("rcMonitor", wintypes.RECT),
        ("rcWork", wintypes.RECT),
        ("dwFlags", wintypes.DWORD),
    ]


def _get_visual_rect(hwnd: int) -> wintypes.RECT | None:
    rect = wintypes.RECT()
    try:
        hr = dwmapi.DwmGetWindowAttribute(
            hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, ctypes.byref(rect), ctypes.sizeof(rect)
        )
        if hr == 0:
            return rect
    except Exception:
        pass
    if user32.GetWindowRect(hwnd, ctypes.byref(rect)):
        return rect
    return None


def _is_cloaked(hwnd: int) -> bool:
    try:
        cloaked = wintypes.DWORD(0)
        hr = dwmapi.DwmGetWindowAttribute(
            hwnd, DWMWA_CLOAKED, ctypes.byref(cloaked), ctypes.sizeof(cloaked)
        )
        return hr == 0 and cloaked.value != 0
    except Exception:
        return False


def _window_on_target_monitor(hwnd: int, tx: int, ty: int, tw: int, th: int) -> bool:
    hmon = user32.MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
    if not hmon:
        return True
    mi = MONITORINFO()
    mi.cbSize = ctypes.sizeof(MONITORINFO)
    if not user32.GetMonitorInfoW(hmon, ctypes.byref(mi)):
        return True
    mr = mi.rcMonitor
    cx = (mr.left + mr.right) // 2
    cy = (mr.top + mr.bottom) // 2
    return (tx - 4 <= cx <= tx + tw + 4) and (ty - 4 <= cy <= ty + th + 4)


def _is_hwnd_fullscreen_on_rect(hwnd: int, target_x: int, target_y: int, target_w: int, target_h: int) -> bool:
    if not hwnd or not user32.IsWindowVisible(hwnd) or user32.IsIconic(hwnd):
        return False

    root = user32.GetAncestor(hwnd, GA_ROOT)
    if root:
        hwnd = root

    pid = wintypes.DWORD()
    user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    if pid.value == OWN_PID:
        return False

    cls_buf = ctypes.create_unicode_buffer(128)
    user32.GetClassNameW(hwnd, cls_buf, 128)
    if cls_buf.value in IGNORED_CLASSES:
        return False

    if _is_cloaked(hwnd):
        return False

    if not _window_on_target_monitor(hwnd, target_x, target_y, target_w, target_h):
        return False

    win_rect = _get_visual_rect(hwnd)
    if win_rect is None:
        return False

    tol = 4
    covers_monitor = (
        win_rect.left <= target_x + tol
        and win_rect.top <= target_y + tol
        and win_rect.right >= target_x + target_w - tol
        and win_rect.bottom >= target_y + target_h - tol
    )
    if covers_monitor:
        return True

    hmon = user32.MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
    mi = MONITORINFO()
    mi.cbSize = ctypes.sizeof(MONITORINFO)
    if hmon and user32.GetMonitorInfoW(hmon, ctypes.byref(mi)):
        work = mi.rcWork
        ww = win_rect.right - win_rect.left
        wh = win_rect.bottom - win_rect.top
        work_w = max(1, work.right - work.left)
        work_h = max(1, work.bottom - work.top)
        if user32.IsZoomed(hwnd) and ww >= work_w * 0.7 and wh >= work_h * 0.7 and win_rect.top <= work.top + 24:
            return True
        if (
            win_rect.left <= work.left + 8
            and win_rect.top <= work.top + 8
            and win_rect.right >= work.right - 8
            and win_rect.bottom >= work.bottom - 8
        ):
            return True
    elif user32.IsZoomed(hwnd):
        return True

    return False


def is_fullscreen_active_on_rect(target_x: int, target_y: int, target_w: int, target_h: int) -> bool:
    """Return True if a fullscreen app, browser (F11/video), or game covers the monitor."""
    try:
        fg = user32.GetForegroundWindow()
        if fg:
            try:
                notif_state = ctypes.c_int(0)
                if shell32.SHQueryUserNotificationState(ctypes.byref(notif_state)) == 0:
                    if notif_state.value in (QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE):
                        root_fg = user32.GetAncestor(fg, GA_ROOT) or fg
                        pid = wintypes.DWORD()
                        user32.GetWindowThreadProcessId(root_fg, ctypes.byref(pid))
                        if pid.value != OWN_PID and _window_on_target_monitor(
                            root_fg, target_x, target_y, target_w, target_h
                        ):
                            return True
            except Exception:
                pass

            if _is_hwnd_fullscreen_on_rect(fg, target_x, target_y, target_w, target_h):
                return True

        return False
    except Exception:
        return False
