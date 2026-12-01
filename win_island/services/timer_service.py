"""Focus countdown timer & stopwatch Live Activity service."""

from __future__ import annotations

import time
from dataclasses import dataclass

from PySide6.QtCore import QObject, QTimer, Signal


@dataclass
class TimerSnapshot:
    mode: str = "countdown"       # "countdown" | "stopwatch"
    active: bool = False          # visible as live activity
    running: bool = False
    total_sec: float = 25 * 60.0
    remaining_sec: float = 25 * 60.0
    elapsed_sec: float = 0.0

    @property
    def progress(self) -> float:
        if self.mode == "stopwatch":
            return (self.elapsed_sec % 60.0) / 60.0
        if self.total_sec <= 0:
            return 0.0
        return max(0.0, min(1.0, 1.0 - (self.remaining_sec / self.total_sec)))

    def formatted(self) -> str:
        secs = int(round(self.elapsed_sec if self.mode == "stopwatch" else self.remaining_sec))
        secs = max(0, secs)
        h, rem = divmod(secs, 3600)
        m, s = divmod(rem, 60)
        if h > 0:
            return f"{h}:{m:02d}:{s:02d}"
        return f"{m:02d}:{s:02d}"


class TimerService(QObject):
    updated = Signal(object)   # TimerSnapshot
    finished = Signal()

    def __init__(self, default_minutes: int = 25, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._state = TimerSnapshot(
            mode="countdown",
            active=False,
            running=False,
            total_sec=max(60.0, default_minutes * 60.0),
            remaining_sec=max(60.0, default_minutes * 60.0),
        )
        self._last_tick = 0.0
        self._timer = QTimer(self)
        self._timer.setInterval(100)
        self._timer.timeout.connect(self._on_tick)

    @property
    def state(self) -> TimerSnapshot:
        return self._state

    def set_mode(self, mode: str) -> None:
        self.reset()
        self._state.mode = "stopwatch" if mode == "stopwatch" else "countdown"
        self.updated.emit(self._state)

    def set_preset_minutes(self, minutes: int) -> None:
        secs = max(10.0, minutes * 60.0)
        self._state.mode = "countdown"
        self._state.total_sec = secs
        self._state.remaining_sec = secs
        self._state.running = False
        self._state.active = False
        self._timer.stop()
        self.updated.emit(self._state)

    def adjust_minutes(self, delta_min: int) -> None:
        if self._state.mode != "countdown":
            return
        new_rem = max(60.0, self._state.remaining_sec + delta_min * 60.0)
        self._state.remaining_sec = new_rem
        if not self._state.active or new_rem > self._state.total_sec:
            self._state.total_sec = new_rem
        self.updated.emit(self._state)

    def start_or_toggle(self) -> None:
        if self._state.running:
            self._state.running = False
            self._timer.stop()
        else:
            if self._state.mode == "countdown" and self._state.remaining_sec <= 0.5:
                self._state.remaining_sec = self._state.total_sec
            self._state.active = True
            self._state.running = True
            self._last_tick = time.monotonic()
            self._timer.start()
        self.updated.emit(self._state)

    def reset(self) -> None:
        self._timer.stop()
        self._state.running = False
        self._state.active = False
        self._state.remaining_sec = self._state.total_sec
        self._state.elapsed_sec = 0.0
        self.updated.emit(self._state)

    def _on_tick(self) -> None:
        now = time.monotonic()
        dt = max(0.0, now - self._last_tick)
        self._last_tick = now
        if not self._state.running:
            return

        if self._state.mode == "stopwatch":
            self._state.elapsed_sec += dt
            self.updated.emit(self._state)
        else:
            self._state.remaining_sec = max(0.0, self._state.remaining_sec - dt)
            self.updated.emit(self._state)
            if self._state.remaining_sec <= 0.0:
                self._state.running = False
                self._state.active = False
                self._timer.stop()
                self.updated.emit(self._state)
                self.finished.emit()
