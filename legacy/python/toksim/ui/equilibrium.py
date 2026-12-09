"""Poloidal cross-section display: vessel, coils, flux surfaces shaded by T_e,
rational q surfaces, separatrix with divertor legs and the ECRH beam."""
from __future__ import annotations

import math

import numpy as np
from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFontMetrics, QPainter, QPainterPath, QPen, QPolygonF
from PySide6.QtWidgets import QSizePolicy, QWidget

from ..physics import geometry as geo
from . import theme


class CrossSection(QWidget):
    def __init__(self, cfg, parent=None):
        super().__init__(parent)
        self.cfg = cfg
        self.state = None
        self.setMinimumSize(300, 380)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Expanding)
        self.te_scale = 25.0

    def set_cfg(self, cfg):
        self.cfg = cfg
        self.update()

    def set_state(self, st):
        """st: dict(alive, te(rho), rho, shift, kappa, delta, q_surfaces{label: rho}, rho_ec, p_ec, mode, zoff)."""
        self.state = st
        self.update()

    def paintEvent(self, _e):
        th = theme.current()
        m = self.cfg.machine
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, True)
        p.fillRect(self.rect(), QColor(th.surface))
        R0, a, k = m.R0, m.a, m.kappa
        # world extent
        rmin, rmax = R0 - 1.75 * a, R0 + 1.75 * a
        zmax = k * a * 1.55
        bar_w = 56
        w, h = self.width() - bar_w - 10, self.height() - 26
        sc = min(w / (rmax - rmin), h / (2 * zmax))
        cx = 8 + (w - sc * (rmax - rmin)) / 2
        cy = 20 + h / 2
        X = lambda R: cx + (R - rmin) * sc
        Y = lambda Z: cy - Z * sc

        def poly(R, Z):
            return QPolygonF([QPointF(X(r), Y(z)) for r, z in zip(R, Z)])

        # TF coil (D-shape) and central solenoid
        rin, rout = R0 - 1.55 * a, R0 + 1.65 * a
        t = np.linspace(-math.pi / 2, math.pi / 2, 60)
        # D-shaped TF coil: straight inboard leg, elliptical outboard leg
        Rtf = rin + (rout - rin) * np.cos(t[::-1])
        Ztf = zmax * 0.95 * np.sin(t[::-1])
        p.setPen(QPen(QColor(th.axis), 1.2))
        p.setBrush(Qt.NoBrush)
        p.drawPolygon(poly(Rtf, Ztf))
        cs = QRectF(X(R0 - 1.72 * a), Y(zmax * 0.85), (0.12 * a) * sc, 1.7 * zmax * sc)
        p.setPen(QPen(QColor(th.axis), 1))
        p.setBrush(QColor(th.raised))
        p.drawRect(cs)
        # PF coils
        for (rr, zz) in ((R0 - 0.9 * a, 1.32 * k * a), (R0 + 0.4 * a, 1.38 * k * a), (R0 + 1.45 * a, 0.75 * k * a),
                         (R0 + 1.45 * a, -0.75 * k * a), (R0 + 0.4 * a, -1.38 * k * a), (R0 - 0.9 * a, -1.32 * k * a)):
            s = 0.09 * a * sc
            p.drawRect(QRectF(X(rr) - s, Y(zz) - s, 2 * s, 2 * s))
        # vacuum vessel / first wall
        Rv, Zv = geo.flux_surface(R0, a * 1.22, k * 1.02, m.delta * 0.85, 1.0, 0.0, n=120)
        p.setPen(QPen(QColor(th.ink2), 1.6))
        p.setBrush(Qt.NoBrush)
        p.drawPolygon(poly(Rv, Zv))
        Rv2, Zv2 = geo.flux_surface(R0, a * 1.32, k * 1.03, m.delta * 0.8, 1.0, 0.0, n=120)
        p.setPen(QPen(QColor(th.axis), 1))
        p.drawPolygon(poly(Rv2, Zv2))

        st = self.state or {}
        alive = st.get("alive", False)
        zoff = st.get("zoff", 0.0)
        kap = st.get("kappa", k)
        dl = st.get("delta", m.delta)
        shift = st.get("shift", 0.0)
        # divertor targets
        xp_r = R0 - dl * a * 1.05
        xp_z = -k * a * 1.08
        p.setPen(QPen(QColor(th.ink2), 3))
        tz = xp_z - 0.42 * a
        p.drawLine(QPointF(X(xp_r - 0.30 * a), Y(tz + 0.05 * a)), QPointF(X(xp_r - 0.18 * a), Y(tz - 0.1 * a)))
        p.drawLine(QPointF(X(xp_r + 0.30 * a), Y(tz - 0.1 * a)), QPointF(X(xp_r + 0.42 * a), Y(tz + 0.05 * a)))

        if alive:
            te_prof = st["te"]
            rho = st["rho"]
            te_max = max(self.te_scale, float(np.max(te_prof)))
            ramp = th.seq
            levels = np.linspace(1.0, 0.05, 20)
            for lv in levels:
                R, Z = geo.flux_surface(R0, a, kap, dl, lv, shift, n=90, zoff=zoff)
                te = float(np.interp(lv, rho, te_prof))
                i = int(round(min(1.0, te / te_max) * (len(ramp) - 1)))
                p.setPen(Qt.NoPen)
                p.setBrush(QColor(ramp[i]))
                p.drawPolygon(poly(R, Z))
            # rational surfaces
            fm = theme.mono_font(7.5)
            p.setFont(fm)
            for lab, rq in st.get("q_surfaces", {}).items():
                if rq is None or rq <= 0.02 or rq >= 0.99:
                    continue
                R, Z = geo.flux_surface(R0, a, kap, dl, rq, shift, n=90, zoff=zoff)
                pen = QPen(QColor(th.ink), 1, Qt.DashLine)
                p.setPen(pen)
                p.setBrush(Qt.NoBrush)
                p.drawPolygon(poly(R, Z))
                j = 8
                p.setPen(QColor(th.ink))
                p.drawText(QPointF(X(R[j]) + 3, Y(Z[j]) - 2), lab)
            # magnetic axis
            p.setPen(QPen(QColor(th.ink), 1.5))
            ax = R0 + shift
            p.drawLine(QPointF(X(ax) - 4, Y(zoff)), QPointF(X(ax) + 4, Y(zoff)))
            p.drawLine(QPointF(X(ax), Y(zoff) - 4), QPointF(X(ax), Y(zoff) + 4))
            # ECRH beam from the upper launcher to the deposition surface
            if st.get("p_ec", 0.0) > 0.05:
                rec = st.get("rho_ec", 0.3)
                R, Z = geo.flux_surface(R0, a, kap, dl, max(rec, 0.02), shift, n=90, zoff=zoff)
                j = 14
                l_r, l_z = R0 + 1.05 * a, k * a * 1.12
                pen = QPen(theme.series(1), 2)
                p.setPen(pen)
                p.drawLine(QPointF(X(l_r), Y(l_z)), QPointF(X(R[j]), Y(Z[j])))
                p.setBrush(theme.series(1))
                p.setPen(QPen(QColor(th.surface), 1.5))
                p.drawEllipse(QPointF(X(R[j]), Y(Z[j])), 4, 4)
                p.setPen(QColor(th.ink2))
                p.drawText(QPointF(X(l_r) + 4, Y(l_z) - 2), f"ECRH {st['p_ec']:.0f} MW")
        # separatrix (drawn whether or not plasma exists, dashed when no plasma)
        Rs, Zs = geo.separatrix(R0, a, kap, dl, zoff=zoff)
        pen = QPen(QColor(th.ink), 1.6 if alive else 1.0, Qt.SolidLine if alive else Qt.DotLine)
        p.setPen(pen)
        p.setBrush(Qt.NoBrush)
        p.drawPolygon(poly(Rs, Zs))
        if alive:
            xz = float(np.min(Zs))
            xr = float(Rs[int(np.argmin(Zs))])
            p.drawLine(QPointF(X(xr), Y(xz)), QPointF(X(xp_r - 0.24 * a), Y(tz - 0.03 * a)))
            p.drawLine(QPointF(X(xr), Y(xz)), QPointF(X(xp_r + 0.36 * a), Y(tz - 0.03 * a)))

        # header
        ft = theme.ui_font(8)
        ft.setBold(True)
        p.setFont(ft)
        p.setPen(QColor(th.ink))
        p.drawText(QRectF(6, 2, self.width(), 16), Qt.AlignLeft | Qt.AlignVCenter, "Poloidal cross-section")
        p.setFont(theme.mono_font(8))
        p.setPen(QColor(th.ink2))
        txt = "NO PLASMA" if not alive else f"{st.get('mode', '')}-mode   R0={R0:.2f} m  a={a:.2f} m  κ={kap:.2f}  δ={dl:.2f}"
        p.drawText(QRectF(160, 2, self.width() - 166, 16), Qt.AlignRight | Qt.AlignVCenter, txt)

        # colour bar (Te)
        bx = self.width() - bar_w + 6
        by, bh = 40, max(80, self.height() - 80)
        ramp = th.seq
        te_max = max(self.te_scale, float(np.max(st["te"])) if alive else self.te_scale)
        for i in range(len(ramp)):
            y = by + bh - (i + 1) * bh / len(ramp)
            p.fillRect(QRectF(bx, y, 12, bh / len(ramp) + 0.5), QColor(ramp[i]))
        p.setPen(QPen(QColor(th.border), 1))
        p.drawRect(QRectF(bx, by, 12, bh))
        p.setFont(theme.mono_font(7.5))
        p.setPen(QColor(th.ink2))
        fm2 = QFontMetrics(p.font())
        for frac in (0.0, 0.25, 0.5, 0.75, 1.0):
            y = by + bh - frac * bh
            p.drawText(QPointF(bx + 15, y + fm2.ascent() / 2 - 1), f"{te_max * frac:.0f}")
        p.drawText(QPointF(bx - 4, by - 8), "Te keV")
        p.end()
