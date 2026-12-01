"""In-memory QQuickImageProvider for album covers, file thumbnails/icons, and 3x vector glyphs."""

from __future__ import annotations

from pathlib import Path
from urllib.parse import unquote

from PySide6.QtCore import QFileInfo, QRectF, QSize, Qt
from PySide6.QtGui import QColor, QImage, QPainter
from PySide6.QtQuick import QQuickImageProvider
from PySide6.QtWidgets import QFileIconProvider

from win_island.qml_ui.glyphs import draw_glyph

IMAGE_EXTS = {".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"}


class IslandImageProvider(QQuickImageProvider):
    def __init__(self) -> None:
        super().__init__(QQuickImageProvider.ImageType.Image)
        self._art_image: QImage | None = None
        self._glyph_cache: dict[str, QImage] = {}
        self._icon_provider = QFileIconProvider()

    def set_album_art(self, img: QImage | None) -> None:
        self._art_image = img.copy() if (img is not None and not img.isNull()) else None

    def requestImage(self, image_id: str, size: QSize, requested_size: QSize) -> QImage:
        path_part = image_id.split("?", 1)[0]

        if path_part == "art":
            if self._art_image is not None and not self._art_image.isNull():
                return self._art_image
            empty = QImage(2, 2, QImage.Format.Format_RGBA8888)
            empty.fill(Qt.GlobalColor.transparent)
            return empty

        if path_part.startswith("glyph/"):
            name = path_part.split("/", 1)[1]
            cached = self._glyph_cache.get(name)
            if cached is None:
                dim = 64
                img = QImage(dim, dim, QImage.Format.Format_RGBA8888)
                img.fill(Qt.GlobalColor.transparent)
                p = QPainter(img)
                draw_glyph(p, name, QRectF(4, 4, dim - 8, dim - 8), QColor(255, 255, 255))
                p.end()
                self._glyph_cache[name] = img
                cached = img
            return cached

        if path_part.startswith("file/"):
            raw_path = unquote(path_part[5:])
            p = Path(raw_path)
            if p.suffix.lower() in IMAGE_EXTS and p.is_file():
                thumb = QImage(str(p))
                if not thumb.isNull():
                    return thumb.scaled(
                        96,
                        96,
                        Qt.AspectRatioMode.KeepAspectRatioByExpanding,
                        Qt.TransformationMode.SmoothTransformation,
                    )
            info = QFileInfo(raw_path)
            icon = self._icon_provider.icon(info)
            return icon.pixmap(QSize(48, 48)).toImage()

        blank = QImage(2, 2, QImage.Format.Format_RGBA8888)
        blank.fill(Qt.GlobalColor.transparent)
        return blank
