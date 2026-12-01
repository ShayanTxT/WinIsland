"""Windows Core Audio master & per-app mixer, mute, device name, and live peak metering."""

from __future__ import annotations

import math
import queue
import random
import time
from dataclasses import dataclass, field

from PySide6.QtCore import QObject, QThread, Signal


@dataclass
class AppAudioSession:
    pid: int
    name: str
    volume: float
    muted: bool
    peak: float


@dataclass
class AudioSnapshot:
    volume: float = 0.5
    muted: bool = False
    peak: float = 0.0
    device_name: str = "Speakers"
    available: bool = True
    app_sessions: list[AppAudioSession] = field(default_factory=list)


class AudioWorker(QObject):
    snapshot_ready = Signal(object)       # AudioSnapshot
    volume_changed = Signal(float, bool)  # (volume, muted)

    def __init__(self) -> None:
        super().__init__()
        self._running = False
        self._ep_vol = None
        self._meter = None
        self._dev_id = ""
        self._dev_name = "Speakers"
        self._last_dev_refresh = 0.0
        self._last_sessions_refresh = 0.0
        self._cached_app_sessions: list[AppAudioSession] = []
        self._prev_vol: float | None = None
        self._prev_mute: bool | None = None
        self._cmd_queue: queue.Queue[tuple[str, int, float]] = queue.Queue()

    def request_set_volume(self, value: float) -> None:
        self._cmd_queue.put(("master_vol", 0, max(0.0, min(1.0, float(value)))))

    def request_toggle_mute(self) -> None:
        self._cmd_queue.put(("master_mute", 0, 0.0))

    def request_set_app_volume(self, pid: int, value: float) -> None:
        self._cmd_queue.put(("app_vol", int(pid), max(0.0, min(1.0, float(value)))))

    def request_toggle_app_mute(self, pid: int) -> None:
        self._cmd_queue.put(("app_mute", int(pid), 0.0))

    def _init_devices(self) -> bool:
        try:
            from pycaw.pycaw import AudioUtilities, IAudioMeterInformation

            dev = AudioUtilities.GetSpeakers()
            if dev is None:
                return False
            dev_id = str(getattr(dev, "id", "") or "")
            if self._ep_vol is not None and dev_id and dev_id == self._dev_id:
                self._last_dev_refresh = time.monotonic()
                return True
            self._dev_id = dev_id
            self._ep_vol = dev.EndpointVolume
            self._meter = dev._dev.Activate(
                IAudioMeterInformation._iid_, 0, None
            ).QueryInterface(IAudioMeterInformation)
            self._dev_name = str(getattr(dev, "FriendlyName", None) or "Speakers")
            self._last_dev_refresh = time.monotonic()
            return True
        except Exception:
            self._dev_id = ""
            self._ep_vol = None
            self._meter = None
            return False

    def _poll_app_sessions(self) -> list[AppAudioSession]:
        from pycaw.pycaw import AudioUtilities, IAudioMeterInformation, ISimpleAudioVolume

        merged: dict[int, AppAudioSession] = {}
        try:
            for s in AudioUtilities.GetAllSessions():
                proc = getattr(s, "Process", None)
                if proc is None:
                    continue
                pid = int(proc.pid)
                raw_name = str(proc.name() or "")
                clean = raw_name[:-4] if raw_name.lower().endswith(".exe") else raw_name
                if not clean:
                    continue
                vol_ctl = s._ctl.QueryInterface(ISimpleAudioVolume)
                v = float(vol_ctl.GetMasterVolume())
                m = bool(vol_ctl.GetMute())
                pk = 0.0
                try:
                    meter = s._ctl.QueryInterface(IAudioMeterInformation)
                    pk = float(meter.GetPeakValue())
                except Exception:
                    pass
                prev = merged.get(pid)
                if prev is None or pk > prev.peak:
                    merged[pid] = AppAudioSession(
                        pid=pid,
                        name=clean,
                        volume=v,
                        muted=m,
                        peak=max(0.0, min(1.0, pk)),
                    )
        except Exception:
            pass
        items = list(merged.values())
        items.sort(key=lambda x: (x.name.lower(), x.pid))
        return items

    def _apply_app_command(self, kind: str, pid: int, val: float) -> None:
        from pycaw.pycaw import AudioUtilities, ISimpleAudioVolume

        try:
            for s in AudioUtilities.GetAllSessions():
                proc = getattr(s, "Process", None)
                if proc is None or int(proc.pid) != pid:
                    continue
                vol_ctl = s._ctl.QueryInterface(ISimpleAudioVolume)
                if kind == "app_vol":
                    vol_ctl.SetMasterVolume(val, None)
                    if val > 0.005 and bool(vol_ctl.GetMute()):
                        vol_ctl.SetMute(0, None)
                elif kind == "app_mute":
                    cur = bool(vol_ctl.GetMute())
                    vol_ctl.SetMute(0 if cur else 1, None)
        except Exception:
            pass

    def run(self) -> None:
        import comtypes

        comtypes.CoInitialize()
        self._running = True
        try:
            self._init_devices()
            while self._running:
                now = time.monotonic()
                if self._ep_vol is None or (now - self._last_dev_refresh > 3.5):
                    self._init_devices()

                app_acted = False
                pending_master_vol: float | None = None
                pending_app_vols: dict[int, float] = {}
                other_cmds: list[tuple[str, int, float]] = []
                while not self._cmd_queue.empty():
                    try:
                        kind, pid, val = self._cmd_queue.get_nowait()
                    except queue.Empty:
                        break
                    if kind == "master_vol":
                        pending_master_vol = val
                    elif kind == "app_vol":
                        pending_app_vols[pid] = val
                    else:
                        if kind == "master_mute":
                            pending_master_vol = None
                        other_cmds.append((kind, pid, val))

                for kind, pid, val in other_cmds:
                    if kind == "master_mute" and self._ep_vol is not None:
                        try:
                            cur_m = bool(self._ep_vol.GetMute())
                            self._ep_vol.SetMute(0 if cur_m else 1, None)
                        except Exception:
                            pass
                    elif kind == "app_mute":
                        pending_app_vols.pop(pid, None)
                        self._apply_app_command(kind, pid, val)
                        app_acted = True

                if pending_master_vol is not None and self._ep_vol is not None:
                    try:
                        self._ep_vol.SetMasterVolumeLevelScalar(pending_master_vol, None)
                        if pending_master_vol > 0.005 and bool(self._ep_vol.GetMute()):
                            self._ep_vol.SetMute(0, None)
                    except Exception:
                        pass

                for pid, val in pending_app_vols.items():
                    self._apply_app_command("app_vol", pid, val)
                    app_acted = True

                if app_acted or (now - self._last_sessions_refresh >= 0.45):
                    self._last_sessions_refresh = now
                    self._cached_app_sessions = self._poll_app_sessions()

                if self._ep_vol is not None:
                    try:
                        vol = float(self._ep_vol.GetMasterVolumeLevelScalar())
                        muted = bool(self._ep_vol.GetMute())
                        peak = float(self._meter.GetPeakValue()) if self._meter is not None else 0.0

                        if self._prev_vol is not None and (
                            abs(vol - self._prev_vol) > 0.004 or muted != self._prev_mute
                        ):
                            self.volume_changed.emit(vol, muted)

                        self._prev_vol = vol
                        self._prev_mute = muted
                        self.snapshot_ready.emit(
                            AudioSnapshot(
                                volume=vol,
                                muted=muted,
                                peak=max(0.0, min(1.0, peak)),
                                device_name=self._dev_name,
                                available=True,
                                app_sessions=list(self._cached_app_sessions),
                            )
                        )
                    except Exception:
                        self._ep_vol = None
                        self._meter = None
                else:
                    self.snapshot_ready.emit(AudioSnapshot(available=False))

                QThread.msleep(45)
        finally:
            comtypes.CoUninitialize()

    def stop(self) -> None:
        self._running = False


class SpectrumSynthesizer:
    """Smooth multi-band equalizer driven by real Windows audio peak levels."""

    def __init__(self, bands: int = 9) -> None:
        self.bands = bands
        self.levels = [0.12] * bands
        self._phase = 0.0

    def step(self, peak: float, playing: bool, dt: float) -> list[float]:
        self._phase += dt * 11.5
        energy = math.pow(max(0.0, min(1.0, peak)), 0.58)
        if playing and energy < 0.06:
            energy = 0.14 + 0.06 * math.sin(self._phase * 0.65)

        center = (self.bands - 1) / 2.0
        for i in range(self.bands):
            if playing:
                # Slight bell envelope peaking toward center bars
                dist = abs(i - center) / max(1.0, center)
                envelope = 1.0 - 0.25 * dist
                wave = 0.56 + 0.44 * math.sin(self._phase + i * 1.1)
                jitter = 0.80 + 0.34 * random.random()
                target = max(0.10, min(1.0, energy * envelope * wave * jitter * 1.28))
            else:
                target = 0.12
            alpha = 1.0 - math.exp(-dt * (23.0 if target > self.levels[i] else 11.0))
            self.levels[i] += (target - self.levels[i]) * alpha
        return list(self.levels)
