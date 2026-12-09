"""Lightweight QPainter charts for the operator console.

StripChart  time-history trend with per-pixel min/max decimation, setpoint and
            limit traces, a legend with live values and a hover crosshair.
XYPlot      profiles and operating-space diagrams with limit lines, optional
            point markers and nearest-x / nearest-point hover readout.

One y axis per chart, by design: quantities with different units go on
separate charts."""
from __future__ import annotations

import math

import numpy as np
from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFontMetrics, QPainter, QPainterPath, QPen, QPolygonF
from PySide6.QtWidgets import QSizePolicy, QWidget

from . import theme

REF = "ref"        # setpoint / reference trace: dashed, secondary ink
LIMIT = "limit"    # operating limit: dashed, critical status colour, always labelled


def nice_step(span, n=4):
    if span <= 0 or not math.isfinite(span):
        return 1.0
    raw = span / n
    mag = 10 ** math.floor(math.log10(raw))
    for m in (1, 2, 2.5, 5, 10):
        if raw <= m * mag:
            return m * mag
    return 10 * mag


def ticks(lo, hi, n=4):
    step = nice_step(hi - lo, n)
    first = math.ceil(lo / step - 1e-9) * step
    out = []
    v = first
    while v <= hi + 1e-9 * step and len(out) < 50:
        out.append(v)
        v += step
    return out, step


def fmt_val(v, step=None):
    if v is None or not math.isfinite(v):
        return "---"
    a = abs(v)
    if step is not None:
        dec = max(0, min(6, -int(math.floor(math.log10(step))) if step < 1 else 0))
        if step < 1 and abs(step * 10 ** dec - round(step * 10 ** dec)) > 1e-6:
            dec += 1
        return f"{v:.{dec}f}"
    if a == 0:
        return "0"
    if a >= 1e5 or a < 1e-3:
        return f"{v:.2e}"
    if a >= 100:
        return f"{v:.1f}"
    if a >= 10:
        return f"{v:.2f}"
    return f"{v:.3f}"


def _series_pen(kind, width=2.0):
    th = theme.current()
    if kind == REF:
        pen = QPen(QColor(th.ink2), 1.2, Qt.DashLine)
    elif kind == LIMIT:
        pen = QPen(QColor(theme.CRITICAL), 1.2, Qt.DashLine)
    else:
        pen = QPen(theme.series(int(kind)), width)
    pen.setCapStyle(Qt.RoundCap)
    pen.setJoinStyle(Qt.RoundJoin)
    return pen


class _ChartBase(QWidget):
    PAD_L = 50
    PAD_R = 8
    PAD_T = 20
    PAD_B = 18

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setMouseTracking(True)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Expanding)
        self.setMinimumSize(220, 120)
        self._hover = None
        self.setAttribute(Qt.WA_OpaquePaintEvent)

    def plot_rect(self):
        return QRectF(self.PAD_L, self.PAD_T, max(10, self.width() - self.PAD_L - self.PAD_R),
                      max(10, self.height() - self.PAD_T - self.PAD_B))

    def leaveEvent(self, _e):
        self._hover = None
        self.update()

    def mouseMoveEvent(self, e):
        self._hover = e.position()
        self.update()

    def _frame(self, p: QPainter, r: QRectF, xt, xs, yt, ys, xfmt=None):
        th = theme.current()
        p.fillRect(self.rect(), QColor(th.surface))
        p.setFont(theme.mono_font(7.5))
        fm = QFontMetrics(p.font())
        grid = QPen(QColor(th.grid), 1)
        p.setPen(grid)
        for v in yt:
            y = ys(v)
            p.drawLine(QPointF(r.left(), y), QPointF(r.right(), y))
        for v in xt:
            x = xs(v)
            p.drawLine(QPointF(x, r.top()), QPointF(x, r.bottom()))
        p.setPen(QPen(QColor(th.axis), 1))
        p.drawLine(QPointF(r.left(), r.bottom()), QPointF(r.right(), r.bottom()))
        p.drawLine(QPointF(r.left(), r.top()), QPointF(r.left(), r.bottom()))
        p.setPen(QColor(th.ink2))
        ystep = (yt[1] - yt[0]) if len(yt) > 1 else None
        for v in yt:
            y = ys(v)
            s = fmt_val(v, ystep)
            p.drawText(QRectF(0, y - 7, r.left() - 4, 14), Qt.AlignRight | Qt.AlignVCenter, s)
        xstep = (xt[1] - xt[0]) if len(xt) > 1 else None
        last_right = -1e9
        for v in xt:
            x = xs(v)
            s = xfmt(v) if xfmt else fmt_val(v, xstep)
            w = fm.horizontalAdvance(s)
            if x - w / 2 < last_right + 6 or x + w / 2 > self.width():
                continue
            p.drawText(QRectF(x - w / 2 - 2, r.bottom() + 2, w + 4, 14), Qt.AlignCenter, s)
            last_right = x + w / 2

    def _tooltip(self, p: QPainter, anchor: QPointF, header: str, rows):
        """rows: list of (pen or None, value_text, label_text)."""
        th = theme.current()
        fb = theme.mono_font(8)
        fb.setBold(True)
        fn = theme.mono_font(8)
        fmb, fmn = QFontMetrics(fb), QFontMetrics(fn)
        vw = max([fmb.horizontalAdvance(v) for _, v, _ in rows] + [0])
        lw = max([fmn.horizontalAdvance(lab) for _, _, lab in rows] + [0])
        w = max(18 + vw + 8 + lw, fmn.horizontalAdvance(header)) + 12
        lh = fmn.height() + 1
        h = lh * (len(rows) + 1) + 8
        x = anchor.x() + 12
        if x + w > self.width() - 2:
            x = anchor.x() - 12 - w
        y = min(max(anchor.y() - h / 2, 2), self.height() - h - 2)
        box = QRectF(x, y, w, h)
        p.setPen(QPen(QColor(th.border), 1))
        p.setBrush(QColor(th.raised))
        p.drawRect(box)
        p.setFont(fn)
        p.setPen(QColor(th.ink2))
        p.drawText(QRectF(x + 6, y + 4, w - 12, lh), Qt.AlignLeft | Qt.AlignVCenter, header)
        for i, (pen, val, lab) in enumerate(rows):
            yy = y + 4 + lh * (i + 1)
            if pen is not None:
                kp = QPen(pen)
                kp.setWidthF(2.0)
                p.setPen(kp)
                p.drawLine(QPointF(x + 6, yy + lh / 2), QPointF(x + 18, yy + lh / 2))
            p.setFont(fb)
            p.setPen(QColor(th.ink))
            p.drawText(QRectF(x + 22, yy, vw, lh), Qt.AlignRight | Qt.AlignVCenter, val)
            p.setFont(fn)
            p.setPen(QColor(th.ink2))
            p.drawText(QRectF(x + 22 + vw + 8, yy, lw + 2, lh), Qt.AlignLeft | Qt.AlignVCenter, lab)


class StripChart(_ChartBase):
    """series: list of (channel, label, kind) where kind is a categorical slot
    index, REF or LIMIT.  limits: list of (value, label) horizontal limit lines."""

    def __init__(self, title, unit, series, ymin=None, ymax=None, limits=(), scale=1.0, parent=None):
        super().__init__(parent)
        self.title = title
        self.unit = unit
        self.series = list(series)
        self.ymin, self.ymax = ymin, ymax
        self.limits = list(limits)
        self.scale = scale
        self.trend = None
        self.window = 120.0
        self._data = []          # list of (t, y)
        self._t_now = 0.0

    def set_source(self, trend):
        self.trend = trend

    def set_window(self, seconds):
        self.window = seconds

    def refresh(self, t_now):
        if self.trend is None:
            return
        self._t_now = t_now
        t_from = None if self.window is None else t_now - self.window
        self._data = []
        for ch, _lab, _k in self.series:
            t, y = self.trend.get(ch, t_from)
            self._data.append((t, y * self.scale if self.scale != 1.0 else y))
        self.update()

    # -------------------------------------------------------------- drawing
    def _xrange(self):
        if self.window is not None:
            x0 = max(0.0, self._t_now - self.window)
            return x0, x0 + self.window
        t0 = min((float(t[0]) for t, _ in self._data if len(t)), default=0.0)
        return t0, max(self._t_now, t0 + 1.0)

    def _yrange(self):
        lo, hi = math.inf, -math.inf
        # measured traces set the scale; reference and limit traces are included
        # only when they are within reach of the data, so a distant setpoint
        # (e.g. the L-H threshold at low current) cannot flatten the measurement
        for (t, y), (_, _, kind) in zip(self._data, self.series):
            if len(y) and kind not in (REF, LIMIT):
                lo = min(lo, float(np.min(y)))
                hi = max(hi, float(np.max(y)))
        meas_hi = hi
        for (t, y), (_, _, kind) in zip(self._data, self.series):
            if len(y) and kind in (REF, LIMIT):
                ylo, yhi = float(np.min(y)), float(np.max(y))
                if not math.isfinite(meas_hi):
                    lo, hi = min(lo, ylo), max(hi, yhi)
                else:
                    span = max(abs(meas_hi), 1e-6)
                    hi = max(hi, min(yhi, meas_hi + 0.6 * span))
                    lo = min(lo, ylo) if ylo >= lo - 0.6 * span else lo
        for v, _ in self.limits:
            if math.isfinite(meas_hi) and v <= abs(meas_hi) * 1.6 + 1e-9:
                hi = max(hi, v)
        if not math.isfinite(lo):
            lo, hi = 0.0, 1.0
        if self.ymin is not None:
            lo = self.ymin if self.ymin <= lo else lo
        if self.ymax is not None:
            hi = max(hi, self.ymax)
        if hi - lo < 1e-9:
            d = max(abs(hi) * 0.1, 1e-3)
            lo, hi = lo - d, hi + d
        span = hi - lo
        hi += 0.06 * span
        if self.ymin is None:
            lo -= 0.06 * span
        return lo, hi

    def _decimate(self, t, y, x0, x1, px):
        n = len(t)
        if n < 2 * px or px < 2:
            return t, y
        edges = np.linspace(x0, x1, px + 1)
        idx = np.searchsorted(t, edges)
        idx = np.unique(np.clip(idx, 0, n - 1))
        if len(idx) < 2:
            return t, y
        mins = np.minimum.reduceat(y, idx)
        maxs = np.maximum.reduceat(y, idx)
        tt = np.repeat(t[idx], 2)
        yy = np.empty(2 * len(idx))
        yy[0::2] = mins
        yy[1::2] = maxs
        tt[-1] = t[-1]
        yy[-1] = y[-1]
        return tt, yy

    def paintEvent(self, _e):
        th = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = self.plot_rect()
        x0, x1 = self._xrange()
        y0, y1 = self._yrange()
        xs = lambda v: r.left() + (v - x0) / (x1 - x0) * r.width()
        ys = lambda v: r.bottom() - (v - y0) / (y1 - y0) * r.height()
        yt, _ = ticks(y0, y1, max(2, int(r.height() / 28)))
        xt, _ = ticks(x0, x1, max(2, int(r.width() / 70)))
        self._frame(p, r, xt, xs, yt, ys)

        # limit lines
        p.setClipRect(r.adjusted(-1, -1, 1, 1))
        p.setFont(theme.mono_font(7))
        for v, lab in self.limits:
            if y0 <= v <= y1:
                p.setPen(_series_pen(LIMIT))
                p.drawLine(QPointF(r.left(), ys(v)), QPointF(r.right(), ys(v)))
                p.setPen(QColor(th.ink2))
                p.drawText(QRectF(r.left() + 3, ys(v) - 12, r.width() - 6, 11), Qt.AlignRight | Qt.AlignVCenter, lab)
        # series (references first so measured traces sit on top)
        order = sorted(range(len(self.series)), key=lambda i: 0 if self.series[i][2] in (REF, LIMIT) else 1)
        px = int(r.width())
        for i in order:
            t, y = self._data[i] if i < len(self._data) else ((), ())
            if len(t) < 2:
                continue
            tt, yy = self._decimate(t, y, x0, x1, px)
            pts = QPolygonF([QPointF(xs(a), ys(b)) for a, b in zip(tt.tolist(), yy.tolist())])
            p.setPen(_series_pen(self.series[i][2]))
            p.drawPolyline(pts)
        p.setClipping(False)

        # header: title + legend with current values
        self._header(p, r)

        # hover crosshair
        if self._hover is not None and r.contains(self._hover) and self._data:
            tx = x0 + (self._hover.x() - r.left()) / r.width() * (x1 - x0)
            rows = []
            snap_x = None
            for (t, y), (ch, lab, kind) in zip(self._data, self.series):
                if len(t) == 0:
                    rows.append((_series_pen(kind), "---", lab))
                    continue
                j = int(np.clip(np.searchsorted(t, tx), 1, len(t) - 1)) if len(t) > 1 else 0
                if len(t) > 1 and abs(t[j - 1] - tx) < abs(t[j] - tx):
                    j -= 1
                if snap_x is None:
                    snap_x = float(t[j])
                rows.append((_series_pen(kind), fmt_val(float(y[j])), lab))
            if snap_x is not None:
                xp = xs(snap_x)
                p.setPen(QPen(QColor(th.ink2), 1))
                p.drawLine(QPointF(xp, r.top()), QPointF(xp, r.bottom()))
                self._tooltip(p, QPointF(xp, self._hover.y()), f"t = {snap_x:.2f} s   [{self.unit}]", rows)
        p.end()

    def _header(self, p, r):
        th = theme.current()
        ft = theme.ui_font(8)
        ft.setBold(True)
        p.setFont(ft)
        fm = QFontMetrics(ft)
        p.setPen(QColor(th.ink))
        title = f"{self.title}  [{self.unit}]" if self.unit else self.title
        p.drawText(QRectF(4, 2, self.width(), 16), Qt.AlignLeft | Qt.AlignVCenter, title)
        x = 4 + fm.horizontalAdvance(title) + 14
        fv = theme.mono_font(7.5)
        p.setFont(fv)
        fmv = QFontMetrics(fv)
        single = len(self.series) == 1
        items = []
        for (t, y), (ch, lab, kind) in zip(self._data, self.series):
            cur = fmt_val(float(y[-1])) if len(y) else "---"
            items.append((kind, cur if single else f"{lab} {cur}", lab))
        need = sum(fmv.horizontalAdvance(txt) + (28 if not single else 12) for _, txt, _ in items)
        compact = not single and x + need > self.width()
        for kind, txt, lab in items:
            text = lab if compact else txt
            w = fmv.horizontalAdvance(text)
            if x + w + 20 > self.width():
                break
            if not single:
                pen = _series_pen(kind)
                pen.setWidthF(2.0)
                p.setPen(pen)
                p.drawLine(QPointF(x, 10), QPointF(x + 12, 10))
                x += 16
            p.setPen(QColor(th.ink2 if not single else th.ink))
            p.drawText(QRectF(x, 2, w + 2, 16), Qt.AlignLeft | Qt.AlignVCenter, text)
            x += w + 12


class XYPlot(_ChartBase):
    """Generic x-y chart.

    set_data(curves) with curves = list of dicts:
      label, x, y, kind (slot / REF / LIMIT), markers (bool), point (bool: draw
      only the last point as an emphasised marker), text (direct label at end)."""

    def __init__(self, title, xlabel, ylabel, xrange=None, yrange=None, hover="x", parent=None):
        super().__init__(parent)
        self.title = title
        self.xlabel = xlabel
        self.ylabel = ylabel
        self.xrange = xrange
        self.yrange = yrange
        self.hover_mode = hover
        self.curves = []
        self.PAD_B = 28

    def set_data(self, curves):
        self.curves = curves
        self.update()

    def _ranges(self):
        if self.xrange is not None:
            x0, x1 = self.xrange
        else:
            xs = [c["x"] for c in self.curves if len(c["x"]) and c.get("kind") != LIMIT]
            x0 = min(float(np.min(a)) for a in xs) if xs else 0.0
            x1 = max(float(np.max(a)) for a in xs) if xs else 1.0
        if self.yrange is not None and self.yrange[1] is not None:
            y0, y1 = self.yrange
        else:
            ys = [np.asarray(c["y"])[np.isfinite(c["y"])] for c in self.curves
                  if len(c["y"]) and c.get("kind") != LIMIT]
            ys = [a for a in ys if len(a)]
            lo = min(float(np.min(a)) for a in ys) if ys else 0.0
            hi = max(float(np.max(a)) for a in ys) if ys else 1.0
            if self.yrange is not None and self.yrange[0] is not None:
                lo = min(lo, self.yrange[0])
                lo = self.yrange[0] if self.yrange[0] <= lo + 1e-12 else lo
            if hi - lo < 1e-9:
                hi = lo + max(abs(lo) * 0.1, 1e-3)
            y0, y1 = lo, hi + 0.08 * (hi - lo)
        if x1 - x0 < 1e-9:
            x1 = x0 + 1.0
        return x0, x1, y0, y1

    def paintEvent(self, _e):
        th = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        r = self.plot_rect()
        x0, x1, y0, y1 = self._ranges()
        xs = lambda v: r.left() + (v - x0) / (x1 - x0) * r.width()
        ys = lambda v: r.bottom() - (v - y0) / (y1 - y0) * r.height()
        yt, _ = ticks(y0, y1, max(2, int(r.height() / 28)))
        xt, _ = ticks(x0, x1, max(2, int(r.width() / 60)))
        self._frame(p, r, xt, xs, yt, ys)
        p.setFont(theme.mono_font(7.5))
        p.setPen(QColor(th.ink2))
        p.drawText(QRectF(r.left(), r.bottom() + 14, r.width(), 13), Qt.AlignCenter, self.xlabel)

        p.setClipRect(r.adjusted(-6, -6, 6, 6))
        order = sorted(range(len(self.curves)), key=lambda i: 0 if self.curves[i].get("kind") in (REF, LIMIT) else 1)
        for i in order:
            c = self.curves[i]
            x = np.asarray(c["x"], dtype=float)
            y = np.asarray(c["y"], dtype=float)
            if len(x) == 0:
                continue
            kind = c.get("kind", 0)
            pen = _series_pen(kind, c.get("width", 2.0))
            if c.get("fade"):
                col = pen.color()
                col.setAlphaF(0.45)
                pen.setColor(col)
                pen.setWidthF(1.5)
            if not c.get("point_only"):
                ok = np.isfinite(y)
                if len(x) > 1 and not c.get("markers_only"):
                    path = QPainterPath()
                    started = False
                    for a, b, g in zip(x.tolist(), y.tolist(), ok.tolist()):
                        if not g:
                            started = False
                            continue
                        if not started:
                            path.moveTo(xs(a), ys(b))
                            started = True
                        else:
                            path.lineTo(xs(a), ys(b))
                    p.setPen(pen)
                    p.setBrush(Qt.NoBrush)
                    p.drawPath(path)
                if c.get("markers"):
                    p.setPen(QPen(QColor(th.surface), 1.5))
                    p.setBrush(pen.color())
                    for a, b, g in zip(x.tolist(), y.tolist(), ok.tolist()):
                        if g:
                            p.drawEllipse(QPointF(xs(a), ys(b)), 3.5, 3.5)
            if c.get("point") and len(x):
                p.setPen(QPen(QColor(th.surface), 2))
                p.setBrush(pen.color())
                p.drawEllipse(QPointF(xs(x[-1]), ys(y[-1])), 5, 5)
            if c.get("text"):
                p.setFont(theme.mono_font(7))
                p.setPen(QColor(th.ink2))
                k = c.get("text_at", -1)
                tx, ty = xs(x[k]), ys(y[k])
                p.drawText(QRectF(tx - 80, ty - 13, 78, 12), Qt.AlignRight | Qt.AlignVCenter, c["text"])
        p.setClipping(False)

        # header and legend
        ft = theme.ui_font(8)
        ft.setBold(True)
        p.setFont(ft)
        fm = QFontMetrics(ft)
        p.setPen(QColor(th.ink))
        title = f"{self.title}  [{self.ylabel}]" if self.ylabel else self.title
        p.drawText(QRectF(4, 2, self.width(), 16), Qt.AlignLeft | Qt.AlignVCenter, title)
        legend = [c for c in self.curves if c.get("legend", True) and c.get("kind") != LIMIT]
        if len(legend) >= 2:
            x = 4 + fm.horizontalAdvance(title) + 14
            p.setFont(theme.mono_font(7.5))
            fmv = QFontMetrics(p.font())
            for c in legend:
                w = fmv.horizontalAdvance(c["label"])
                if x + w + 20 > self.width():
                    break
                pen = _series_pen(c.get("kind", 0))
                pen.setWidthF(2.0)
                p.setPen(pen)
                if c.get("markers_only"):
                    p.setBrush(pen.color())
                    p.setPen(Qt.NoPen)
                    p.drawEllipse(QPointF(x + 6, 10), 3.5, 3.5)
                else:
                    p.drawLine(QPointF(x, 10), QPointF(x + 12, 10))
                x += 16
                p.setPen(QColor(th.ink2))
                p.drawText(QRectF(x, 2, w + 2, 16), Qt.AlignLeft | Qt.AlignVCenter, c["label"])
                x += w + 12

        # hover
        if self._hover is not None and r.contains(self._hover) and self.curves:
            hx = x0 + (self._hover.x() - r.left()) / r.width() * (x1 - x0)
            if self.hover_mode == "x":
                rows = []
                snap = None
                for c in self.curves:
                    if c.get("kind") == LIMIT or len(c["x"]) == 0 or c.get("legend") is False:
                        continue
                    x = np.asarray(c["x"])
                    j = int(np.argmin(np.abs(x - hx)))
                    if snap is None:
                        snap = float(x[j])
                    rows.append((_series_pen(c.get("kind", 0)), fmt_val(float(c["y"][j])), c["label"]))
                if snap is not None:
                    xp = xs(snap)
                    p.setPen(QPen(QColor(th.ink2), 1))
                    p.drawLine(QPointF(xp, r.top()), QPointF(xp, r.bottom()))
                    self._tooltip(p, QPointF(xp, self._hover.y()), f"{self.xlabel} = {fmt_val(snap)}", rows)
            else:
                best = None
                for c in self.curves:
                    if c.get("kind") == LIMIT or len(c["x"]) == 0:
                        continue
                    px = np.array([xs(v) for v in c["x"]])
                    py = np.array([ys(v) for v in c["y"]])
                    d = (px - self._hover.x()) ** 2 + (py - self._hover.y()) ** 2
                    j = int(np.nanargmin(d))
                    if best is None or d[j] < best[0]:
                        best = (d[j], c, j)
                if best is not None and best[0] < 24 ** 2:
                    _, c, j = best
                    xp, yp = xs(c["x"][j]), ys(c["y"][j])
                    p.setPen(QPen(QColor(th.ink), 1))
                    p.setBrush(Qt.NoBrush)
                    p.drawEllipse(QPointF(xp, yp), 6, 6)
                    hdr = c["label"] + (f"  t={c['t'][j]:.1f} s" if "t" in c else "")
                    self._tooltip(p, QPointF(xp, yp), hdr,
                                  [(None, fmt_val(float(c["x"][j])), self.xlabel),
                                   (None, fmt_val(float(c["y"][j])), self.ylabel)])
        p.end()


class MarginBar(QWidget):
    """Horizontal bar showing a quantity against warning / trip thresholds.
    The fill uses the neutral series colour; threshold ticks carry the status
    colours and the numeric value is always printed, so state never relies
    on colour alone."""

    def __init__(self, label, unit, vmin, vmax, warn=None, trip=None, invert=False, parent=None):
        super().__init__(parent)
        self.label, self.unit = label, unit
        self.vmin, self.vmax = vmin, vmax
        self.warn, self.trip = warn, trip
        self.invert = invert          # True: low values are bad
        self.value = None
        self.setMinimumHeight(20)
        self.setMaximumHeight(22)
        self.setMinimumWidth(200)

    def set_value(self, v):
        self.value = v
        self.update()

    def state(self):
        v = self.value
        if v is None:
            return ""
        if self.trip is not None and ((v <= self.trip) if self.invert else (v >= self.trip)):
            return "TRIP"
        if self.warn is not None and ((v <= self.warn) if self.invert else (v >= self.warn)):
            return "WARN"
        return "OK"

    def paintEvent(self, _e):
        th = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, False)
        p.fillRect(self.rect(), QColor(th.window))
        p.setFont(theme.mono_font(8))
        lw = 150
        vw = 120
        p.setPen(QColor(th.ink2))
        p.drawText(QRectF(2, 0, lw - 4, self.height()), Qt.AlignLeft | Qt.AlignVCenter, self.label)
        bar = QRectF(lw, 4, max(20, self.width() - lw - vw), self.height() - 8)
        p.fillRect(bar, QColor(th.surface))
        p.setPen(QPen(QColor(th.border), 1))
        p.drawRect(bar)
        sx = lambda v: bar.left() + (min(max(v, self.vmin), self.vmax) - self.vmin) / (self.vmax - self.vmin) * bar.width()
        if self.value is not None:
            fill = QRectF(bar.left(), bar.top() + 2, sx(self.value) - bar.left(), bar.height() - 4)
            p.fillRect(fill, theme.series(0))
        for thr, col in ((self.warn, theme.WARNING), (self.trip, theme.CRITICAL)):
            if thr is not None:
                p.setPen(QPen(QColor(col), 2))
                p.drawLine(QPointF(sx(thr), bar.top() - 2), QPointF(sx(thr), bar.bottom() + 2))
        st = self.state()
        txt = "---" if self.value is None else f"{fmt_val(self.value)} {self.unit}"
        p.setPen(QColor(th.ink))
        p.drawText(QRectF(bar.right() + 6, 0, vw - 52, self.height()), Qt.AlignLeft | Qt.AlignVCenter, txt)
        if st in ("WARN", "TRIP"):
            col = theme.WARNING if st == "WARN" else theme.CRITICAL
            box = QRectF(self.width() - 44, 3, 42, self.height() - 6)
            p.fillRect(box, QColor(col))
            p.setPen(QColor("#0b0b0b") if st == "WARN" else QColor("#ffffff"))
            p.drawText(box, Qt.AlignCenter, st)
        p.end()
