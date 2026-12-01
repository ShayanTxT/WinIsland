"""Anti-aliased QPainter vector glyphs for WinIsland QML VectorIcon."""

from __future__ import annotations

import math

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QPainter, QPainterPath, QPen, QPolygonF


def draw_glyph(p: QPainter, kind: str, rect: QRectF, color: QColor) -> None:
    """Render a vector icon centered within `rect` using `color`."""
    p.save()
    p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
    cx, cy = rect.center().x(), rect.center().y()
    s = min(rect.width(), rect.height())
    stroke = max(1.4, s * 0.095)

    if kind == "play":
        r = s * 0.36
        poly = QPolygonF([
            QPointF(cx - r * 0.55, cy - r * 0.85),
            QPointF(cx + r * 0.92, cy),
            QPointF(cx - r * 0.55, cy + r * 0.85),
        ])
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(color)
        p.drawPolygon(poly)

    elif kind == "pause":
        bw = max(2.2, s * 0.16)
        bh = s * 0.56
        gap = s * 0.14
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(color)
        p.drawRoundedRect(QRectF(cx - gap - bw, cy - bh / 2, bw, bh), bw / 2, bw / 2)
        p.drawRoundedRect(QRectF(cx + gap, cy - bh / 2, bw, bh), bw / 2, bw / 2)

    elif kind == "next":
        r = s * 0.28
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(color)
        p.drawPolygon(QPolygonF([
            QPointF(cx - r * 1.1, cy - r * 0.85),
            QPointF(cx + r * 0.05, cy),
            QPointF(cx - r * 1.1, cy + r * 0.85),
        ]))
        p.drawPolygon(QPolygonF([
            QPointF(cx - r * 0.05, cy - r * 0.85),
            QPointF(cx + r * 1.05, cy),
            QPointF(cx - r * 0.05, cy + r * 0.85),
        ]))

    elif kind == "prev":
        r = s * 0.28
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(color)
        p.drawPolygon(QPolygonF([
            QPointF(cx + r * 1.1, cy - r * 0.85),
            QPointF(cx - r * 0.05, cy),
            QPointF(cx + r * 1.1, cy + r * 0.85),
        ]))
        p.drawPolygon(QPolygonF([
            QPointF(cx + r * 0.05, cy - r * 0.85),
            QPointF(cx - r * 1.05, cy),
            QPointF(cx + r * 0.05, cy + r * 0.85),
        ]))

    elif kind in ("speaker", "muted"):
        r = s * 0.34
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(color)
        p.drawPolygon(QPolygonF([
            QPointF(cx - r * 0.95, cy - r * 0.38),
            QPointF(cx - r * 0.42, cy - r * 0.38),
            QPointF(cx + r * 0.15, cy - r * 0.82),
            QPointF(cx + r * 0.15, cy + r * 0.82),
            QPointF(cx - r * 0.42, cy + r * 0.38),
            QPointF(cx - r * 0.95, cy + r * 0.38),
        ]))
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(Qt.BrushStyle.NoBrush)
        if kind == "muted":
            p.drawLine(QPointF(cx + r * 0.38, cy - r * 0.38), QPointF(cx + r * 0.98, cy + r * 0.38))
            p.drawLine(QPointF(cx + r * 0.98, cy - r * 0.38), QPointF(cx + r * 0.38, cy + r * 0.38))
        else:
            p.drawArc(QRectF(cx - r * 0.1, cy - r * 0.48, r * 0.72, r * 0.96), -48 * 16, 96 * 16)
            p.drawArc(QRectF(cx - r * 0.2, cy - r * 0.82, r * 1.25, r * 1.64), -50 * 16, 100 * 16)

    elif kind == "mixer":
        r = s * 0.35
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        for dx, ky in ((-r * 0.65, cy - r * 0.2), (0.0, cy + r * 0.25), (r * 0.65, cy - r * 0.35)):
            p.drawLine(QPointF(cx + dx, cy - r * 0.85), QPointF(cx + dx, cy + r * 0.85))
            p.setBrush(color)
            p.drawEllipse(QPointF(cx + dx, ky), stroke * 1.05, stroke * 1.05)

    elif kind == "timer":
        r = s * 0.36
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawEllipse(QPointF(cx, cy + r * 0.08), r * 0.85, r * 0.85)
        p.drawLine(QPointF(cx, cy + r * 0.08), QPointF(cx, cy - r * 0.38))
        p.drawLine(QPointF(cx, cy + r * 0.08), QPointF(cx + r * 0.34, cy + r * 0.24))
        p.drawLine(QPointF(cx - r * 0.28, cy - r * 0.95), QPointF(cx + r * 0.28, cy - r * 0.95))

    elif kind == "bell":
        r = s * 0.34
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(Qt.BrushStyle.NoBrush)
        path = QPainterPath()
        path.moveTo(cx - r * 0.72, cy + r * 0.42)
        path.cubicTo(
            QPointF(cx - r * 0.56, cy - r * 0.25),
            QPointF(cx - r * 0.48, cy - r * 0.78),
            QPointF(cx, cy - r * 0.78),
        )
        path.cubicTo(
            QPointF(cx + r * 0.48, cy - r * 0.78),
            QPointF(cx + r * 0.56, cy - r * 0.25),
            QPointF(cx + r * 0.72, cy + r * 0.42),
        )
        path.lineTo(cx - r * 0.72, cy + r * 0.42)
        p.drawPath(path)
        p.drawArc(QRectF(cx - r * 0.2, cy + r * 0.36, r * 0.4, r * 0.4), 180 * 16, 180 * 16)

    elif kind == "folder":
        r = s * 0.35
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
        p.setBrush(Qt.BrushStyle.NoBrush)
        path = QPainterPath()
        path.moveTo(cx - r * 0.92, cy - r * 0.58)
        path.lineTo(cx - r * 0.22, cy - r * 0.58)
        path.lineTo(cx - r * 0.02, cy - r * 0.30)
        path.lineTo(cx + r * 0.92, cy - r * 0.30)
        path.lineTo(cx + r * 0.92, cy + r * 0.65)
        path.lineTo(cx - r * 0.92, cy + r * 0.65)
        path.closeSubpath()
        p.drawPath(path)

    elif kind == "clipboard":
        r = s * 0.34
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRoundedRect(QRectF(cx - r * 0.68, cy - r * 0.58, r * 1.36, r * 1.42), r * 0.22, r * 0.22)
        p.drawRoundedRect(QRectF(cx - r * 0.32, cy - r * 0.85, r * 0.64, r * 0.36), r * 0.14, r * 0.14)
        p.drawLine(QPointF(cx - r * 0.32, cy - r * 0.04), QPointF(cx + r * 0.32, cy - r * 0.04))
        p.drawLine(QPointF(cx - r * 0.32, cy + r * 0.32), QPointF(cx + r * 0.20, cy + r * 0.32))

    elif kind == "system":
        r = s * 0.34
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRoundedRect(QRectF(cx - r * 0.65, cy - r * 0.65, r * 1.3, r * 1.3), r * 0.24, r * 0.24)
        p.drawLine(QPointF(cx - r * 0.48, cy + r * 0.15), QPointF(cx - r * 0.18, cy + r * 0.15))
        p.drawLine(QPointF(cx - r * 0.18, cy + r * 0.15), QPointF(cx - r * 0.02, cy - r * 0.28))
        p.drawLine(QPointF(cx - r * 0.02, cy - r * 0.28), QPointF(cx + r * 0.16, cy + r * 0.30))
        p.drawLine(QPointF(cx + r * 0.16, cy + r * 0.30), QPointF(cx + r * 0.32, cy))
        p.drawLine(QPointF(cx + r * 0.32, cy), QPointF(cx + r * 0.48, cy))

    elif kind == "settings":
        r = s * 0.34
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawEllipse(QPointF(cx, cy), r * 0.42, r * 0.42)
        for i in range(6):
            ang = math.radians(i * 60.0)
            p.drawLine(
                QPointF(cx + math.cos(ang) * r * 0.60, cy + math.sin(ang) * r * 0.60),
                QPointF(cx + math.cos(ang) * r * 0.88, cy + math.sin(ang) * r * 0.88),
            )

    elif kind == "note":
        r = s * 0.32
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(color)
        p.drawEllipse(QPointF(cx - r * 0.38, cy + r * 0.48), r * 0.28, r * 0.22)
        p.drawEllipse(QPointF(cx + r * 0.46, cy + r * 0.34), r * 0.28, r * 0.22)
        p.drawLine(QPointF(cx - r * 0.14, cy + r * 0.44), QPointF(cx - r * 0.14, cy - r * 0.58))
        p.drawLine(QPointF(cx + r * 0.70, cy + r * 0.30), QPointF(cx + r * 0.70, cy - r * 0.72))
        p.drawLine(QPointF(cx - r * 0.14, cy - r * 0.58), QPointF(cx + r * 0.70, cy - r * 0.72))

    elif kind == "mic":
        r = s * 0.34
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRoundedRect(QRectF(cx - r * 0.30, cy - r * 0.78, r * 0.60, r * 0.96), r * 0.30, r * 0.30)
        p.drawArc(QRectF(cx - r * 0.58, cy - r * 0.32, r * 1.16, r * 0.88), 180 * 16, 180 * 16)
        p.drawLine(QPointF(cx, cy + r * 0.56), QPointF(cx, cy + r * 0.88))
        p.drawLine(QPointF(cx - r * 0.35, cy + r * 0.88), QPointF(cx + r * 0.35, cy + r * 0.88))

    elif kind == "cam":
        r = s * 0.34
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRoundedRect(QRectF(cx - r * 0.85, cy - r * 0.50, r * 1.15, r * 1.0), r * 0.22, r * 0.22)
        p.drawPolygon(QPolygonF([
            QPointF(cx + r * 0.38, cy - r * 0.18),
            QPointF(cx + r * 0.90, cy - r * 0.45),
            QPointF(cx + r * 0.90, cy + r * 0.45),
            QPointF(cx + r * 0.38, cy + r * 0.18),
        ]))

    elif kind == "lock":
        r = s * 0.34
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRoundedRect(QRectF(cx - r * 0.68, cy - r * 0.12, r * 1.36, r * 0.96), r * 0.22, r * 0.22)
        p.drawArc(QRectF(cx - r * 0.42, cy - r * 0.85, r * 0.84, r * 0.95), 0, 180 * 16)

    elif kind == "pin":
        r = s * 0.32
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawEllipse(QPointF(cx, cy - r * 0.34), r * 0.42, r * 0.42)
        p.drawLine(QPointF(cx, cy + r * 0.08), QPointF(cx, cy + r * 0.85))

    elif kind == "copy":
        r = s * 0.33
        p.setPen(QPen(color, stroke, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawRoundedRect(QRectF(cx - r * 0.22, cy - r * 0.22, r * 0.95, r * 0.95), r * 0.16, r * 0.16)
        p.drawLine(QPointF(cx - r * 0.22, cy + r * 0.35), QPointF(cx - r * 0.72, cy + r * 0.35))
        p.drawLine(QPointF(cx - r * 0.72, cy + r * 0.35), QPointF(cx - r * 0.72, cy - r * 0.72))
        p.drawLine(QPointF(cx - r * 0.72, cy - r * 0.72), QPointF(cx + r * 0.35, cy - r * 0.72))
        p.drawLine(QPointF(cx + r * 0.35, cy - r * 0.72), QPointF(cx + r * 0.35, cy - r * 0.22))

    elif kind == "close":
        r = s * 0.26
        p.setPen(QPen(color, stroke * 1.1, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap))
        p.drawLine(QPointF(cx - r, cy - r), QPointF(cx + r, cy + r))
        p.drawLine(QPointF(cx + r, cy - r), QPointF(cx - r, cy + r))

    p.restore()
