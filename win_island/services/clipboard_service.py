"""Clipboard history service capturing recent text snippets inside the Island."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime

from PySide6.QtCore import QObject, Signal
from PySide6.QtWidgets import QApplication


@dataclass
class ClipItem:
    item_id: int
    text: str
    time_str: str
    pinned: bool = False


class ClipboardService(QObject):
    history_updated = Signal(list)  # list[ClipItem]

    def __init__(self, max_items: int = 16, parent: QObject | None = None) -> None:
        super().__init__(parent)
        self._max_items = max_items
        self._items: list[ClipItem] = []
        self._next_id = 1
        self._ignore_next = False
        self._cb = QApplication.clipboard()
        self._cb.dataChanged.connect(self._on_clipboard_changed)

        # Capture initial clipboard text if present
        initial = (self._cb.text() or "").strip()
        if initial:
            self._push_text(initial)

    @property
    def items(self) -> list[ClipItem]:
        return list(self._items)

    def _on_clipboard_changed(self) -> None:
        if self._ignore_next:
            self._ignore_next = False
            return
        text = self._cb.text()
        if text and text.strip():
            self._push_text(text)

    def _push_text(self, text: str) -> None:
        # Preserve pinned status if duplicate text arrives
        was_pinned = False
        kept: list[ClipItem] = []
        for it in self._items:
            if it.text == text:
                was_pinned = it.pinned
            else:
                kept.append(it)

        new_item = ClipItem(
            item_id=self._next_id,
            text=text,
            time_str=datetime.now().strftime("%H:%M"),
            pinned=was_pinned,
        )
        self._next_id += 1
        kept.insert(0, new_item)

        # Sort pinned first while maintaining recency order, cap length
        pinned = [x for x in kept if x.pinned]
        unpinned = [x for x in kept if not x.pinned]
        self._items = (pinned + unpinned)[: self._max_items]
        self.history_updated.emit(list(self._items))

    def copy_item(self, item_id: int) -> None:
        for it in self._items:
            if it.item_id == item_id:
                self._ignore_next = True
                self._cb.setText(it.text)
                break

    def toggle_pin(self, item_id: int) -> None:
        for it in self._items:
            if it.item_id == item_id:
                it.pinned = not it.pinned
                break
        pinned = [x for x in self._items if x.pinned]
        unpinned = [x for x in self._items if not x.pinned]
        self._items = pinned + unpinned
        self.history_updated.emit(list(self._items))

    def remove_item(self, item_id: int) -> None:
        self._items = [x for x in self._items if x.item_id != item_id]
        self.history_updated.emit(list(self._items))

    def clear_unpinned(self) -> None:
        self._items = [x for x in self._items if x.pinned]
        self.history_updated.emit(list(self._items))
