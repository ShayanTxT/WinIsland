"""Live Windows Toast notification watcher via WinRT UserNotificationListener."""

from __future__ import annotations

import json
import queue
import time
from dataclasses import dataclass

from PySide6.QtCore import QObject, QThread, Signal

from win_island.bridge import get_native_bridge


@dataclass
class ToastItem:
    notif_id: int
    app: str
    title: str
    body: str
    ts_ms: int


class NotificationWorker(QObject):
    items_updated = Signal(list, str)       # (list[ToastItem], access_status)
    new_notification = Signal(object)       # ToastItem

    def __init__(self) -> None:
        super().__init__()
        self._running = False
        self._dismiss_queue: queue.Queue[int] = queue.Queue()
        self._seen_ids: set[int] = set()
        self._initialized = False

    def dismiss(self, notif_id: int) -> None:
        self._dismiss_queue.put(int(notif_id))

    def run(self) -> None:
        self._running = True
        bridge = get_native_bridge()
        last_poll = -10.0

        while self._running:
            while not self._dismiss_queue.empty():
                try:
                    nid = self._dismiss_queue.get_nowait()
                    if bridge is not None:
                        bridge.RemoveNotification(nid)
                except Exception:
                    pass

            now = time.monotonic()
            if now - last_poll >= 2.5:
                last_poll = now
                if bridge is None:
                    bridge = get_native_bridge()
                if bridge is not None:
                    try:
                        raw = str(bridge.GetNotificationsSnapshot())
                        data = json.loads(raw)
                        access = str(data.get("access") or "Unknown")
                        raw_items = data.get("items") or []
                        items = [
                            ToastItem(
                                notif_id=int(it.get("id") or 0),
                                app=str(it.get("app") or "System"),
                                title=str(it.get("title") or ""),
                                body=str(it.get("body") or ""),
                                ts_ms=int(it.get("ts") or 0),
                            )
                            for it in raw_items
                        ]
                        items.sort(key=lambda x: (x.ts_ms, x.notif_id), reverse=True)

                        current_ids = {it.notif_id for it in items}
                        if not self._initialized:
                            self._seen_ids = current_ids
                            self._initialized = True
                        else:
                            new_ones = [
                                it for it in items if it.notif_id not in self._seen_ids
                            ]
                            self._seen_ids |= current_ids
                            if new_ones:
                                # Emit most recent new notification for OSD banner
                                self.new_notification.emit(new_ones[0])

                        self.items_updated.emit(items, access)
                    except Exception:
                        pass

            QThread.msleep(150)

    def stop(self) -> None:
        self._running = False
