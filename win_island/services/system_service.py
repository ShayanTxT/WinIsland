"""System telemetry, Lock-key watcher, and Microphone/Camera privacy monitor."""

from __future__ import annotations

import ctypes
import subprocess
import time
import winreg
from dataclasses import dataclass, field

import psutil
from PySide6.QtCore import QObject, QThread, Signal

VK_CAPITAL = 0x14
VK_NUMLOCK = 0x90


@dataclass
class SystemStats:
    cpu_pct: float = 0.0
    ram_pct: float = 0.0
    ram_used_gb: float = 0.0
    ram_total_gb: float = 0.0
    net_down_kbps: float = 0.0
    net_up_kbps: float = 0.0
    gpu_pct: float | None = None
    gpu_temp: int | None = None
    gpu_vram_pct: float | None = None
    battery_pct: int | None = None
    battery_plugged: bool = True


@dataclass
class PrivacyStatus:
    mic_apps: list[str] = field(default_factory=list)
    cam_apps: list[str] = field(default_factory=list)

    @property
    def mic_active(self) -> bool:
        return bool(self.mic_apps)

    @property
    def cam_active(self) -> bool:
        return bool(self.cam_apps)


def _is_key_toggled(vk: int) -> bool:
    return bool(ctypes.windll.user32.GetKeyState(vk) & 1)


def _clean_consent_name(raw: str) -> str:
    # NonPackaged registry keys look like C:#Program Files#...#chrome.exe
    leaf = raw.split("#")[-1].split("\\")[-1]
    if leaf.lower().endswith(".exe"):
        leaf = leaf[:-4]
    if "_" in leaf and ("." in leaf):
        leaf = leaf.split("_")[0].split(".")[-1]
    return leaf or raw


def _query_capability_active(cap: str) -> list[str]:
    active: list[str] = []
    base = rf"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{cap}"
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, base) as root:
            sub_cnt = winreg.QueryInfoKey(root)[0]
            for i in range(sub_cnt):
                sub = winreg.EnumKey(root, i)
                if sub == "NonPackaged":
                    try:
                        with winreg.OpenKey(root, "NonPackaged") as npk:
                            np_cnt = winreg.QueryInfoKey(npk)[0]
                            for j in range(np_cnt):
                                app = winreg.EnumKey(npk, j)
                                with winreg.OpenKey(npk, app) as ak:
                                    try:
                                        stop, _ = winreg.QueryValueEx(ak, "LastUsedTimeStop")
                                        if stop == 0:
                                            active.append(_clean_consent_name(app))
                                    except FileNotFoundError:
                                        pass
                    except Exception:
                        pass
                else:
                    try:
                        with winreg.OpenKey(root, sub) as ak:
                            stop, _ = winreg.QueryValueEx(ak, "LastUsedTimeStop")
                            if stop == 0:
                                active.append(_clean_consent_name(sub))
                    except FileNotFoundError:
                        pass
    except Exception:
        pass
    return list(dict.fromkeys(active))


def _query_nvidia_smi() -> tuple[float | None, int | None, float | None]:
    try:
        flags = getattr(subprocess, "CREATE_NO_WINDOW", 0x08000000)
        res = subprocess.run(
            [
                "nvidia-smi",
                "--query-gpu=utilization.gpu,temperature.gpu,memory.used,memory.total",
                "--format=csv,noheader,nounits",
            ],
            capture_output=True,
            text=True,
            timeout=1.5,
            creationflags=flags,
        )
        if res.returncode != 0 or not res.stdout.strip():
            return None, None, None
        parts = [p.strip() for p in res.stdout.strip().splitlines()[0].split(",")]
        if len(parts) < 4:
            return None, None, None
        gpu_util = float(parts[0])
        temp = int(float(parts[1]))
        mem_used = float(parts[2])
        mem_total = max(1.0, float(parts[3]))
        return gpu_util, temp, (mem_used / mem_total) * 100.0
    except Exception:
        return None, None, None


class SystemWorker(QObject):
    stats_updated = Signal(object)       # SystemStats
    lock_key_toggled = Signal(str, bool) # ("caps" | "num", is_on)
    privacy_updated = Signal(object)     # PrivacyStatus
    privacy_alert = Signal(str, str)     # ("mic" | "cam", app_name)

    def __init__(self) -> None:
        super().__init__()
        self._running = False

    def run(self) -> None:
        self._running = True
        psutil.cpu_percent(interval=None)
        prev_net = psutil.net_io_counters()
        prev_net_t = time.monotonic()
        last_stats_t = 0.0
        last_priv_t = 0.0
        last_gpu_t = -10.0
        gpu_cache: tuple[float | None, int | None, float | None] = (None, None, None)

        prev_caps = _is_key_toggled(VK_CAPITAL)
        prev_num = _is_key_toggled(VK_NUMLOCK)
        prev_mic: list[str] = []
        prev_cam: list[str] = []
        priv_inited = False

        while self._running:
            now = time.monotonic()

            cur_caps = _is_key_toggled(VK_CAPITAL)
            if cur_caps != prev_caps:
                prev_caps = cur_caps
                self.lock_key_toggled.emit("caps", cur_caps)

            cur_num = _is_key_toggled(VK_NUMLOCK)
            if cur_num != prev_num:
                prev_num = cur_num
                self.lock_key_toggled.emit("num", cur_num)

            # Privacy indicator check every 600ms
            if now - last_priv_t >= 0.6:
                last_priv_t = now
                mic = _query_capability_active("microphone")
                cam = _query_capability_active("webcam")
                if not priv_inited:
                    priv_inited = True
                    prev_mic, prev_cam = mic, cam
                    self.privacy_updated.emit(PrivacyStatus(mic_apps=mic, cam_apps=cam))
                elif mic != prev_mic or cam != prev_cam:
                    new_cam = [a for a in cam if a not in prev_cam]
                    new_mic = [a for a in mic if a not in prev_mic]
                    prev_mic, prev_cam = mic, cam
                    self.privacy_updated.emit(PrivacyStatus(mic_apps=mic, cam_apps=cam))
                    if new_cam:
                        self.privacy_alert.emit("cam", new_cam[0])
                    elif new_mic:
                        self.privacy_alert.emit("mic", new_mic[0])

            # Telemetry every 1.0s
            if now - last_stats_t >= 1.0:
                last_stats_t = now
                cpu = psutil.cpu_percent(interval=None)
                vm = psutil.virtual_memory()
                ram_used = vm.used / (1024 ** 3)
                ram_total = vm.total / (1024 ** 3)

                net = psutil.net_io_counters()
                dt = max(0.1, now - prev_net_t)
                down_kbps = max(0.0, (net.bytes_recv - prev_net.bytes_recv) / 1024.0 / dt)
                up_kbps = max(0.0, (net.bytes_sent - prev_net.bytes_sent) / 1024.0 / dt)
                prev_net = net
                prev_net_t = now

                if now - last_gpu_t >= 3.0:
                    last_gpu_t = now
                    gpu_cache = _query_nvidia_smi()

                batt_pct = None
                batt_plugged = True
                try:
                    bat = psutil.sensors_battery()
                    if bat is not None:
                        batt_pct = int(round(bat.percent))
                        batt_plugged = bool(bat.power_plugged)
                except Exception:
                    pass

                self.stats_updated.emit(
                    SystemStats(
                        cpu_pct=cpu,
                        ram_pct=vm.percent,
                        ram_used_gb=ram_used,
                        ram_total_gb=ram_total,
                        net_down_kbps=down_kbps,
                        net_up_kbps=up_kbps,
                        gpu_pct=gpu_cache[0],
                        gpu_temp=gpu_cache[1],
                        gpu_vram_pct=gpu_cache[2],
                        battery_pct=batt_pct,
                        battery_plugged=batt_plugged,
                    )
                )

            QThread.msleep(80)

    def stop(self) -> None:
        self._running = False
