"""Operator console panels.  Each panel implements refresh(engine) and is only
refreshed while visible."""
from __future__ import annotations

import math

import numpy as np
from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (QCheckBox, QComboBox, QDoubleSpinBox, QFormLayout, QGridLayout, QGroupBox,
                               QHBoxLayout, QHeaderView, QLabel, QPushButton, QSplitter, QTableWidget,
                               QTableWidgetItem, QVBoxLayout, QWidget, QAbstractItemView)

from ..physics.radiation import SEED_SPECIES
from . import theme
from .equilibrium import CrossSection
from .plot import LIMIT, REF, MarginBar, StripChart, XYPlot, fmt_val
from .widgets import KVTable, StateLabel, f1


def _grid(charts, cols):
    w = QWidget()
    g = QGridLayout(w)
    g.setContentsMargins(2, 2, 2, 2)
    g.setSpacing(2)
    for i, c in enumerate(charts):
        g.addWidget(c, i // cols, i % cols)
    return w


class Panel(QWidget):
    title = ""

    def __init__(self, engine, parent=None):
        super().__init__(parent)
        self.eng = engine
        self.charts: list[StripChart] = []

    def set_engine(self, engine):
        self.eng = engine
        for c in self.charts:
            c.set_source(engine.trend)

    def set_window(self, seconds):
        for c in self.charts:
            c.set_window(seconds)

    def _mk(self, *a, **kw):
        c = StripChart(*a, **kw)
        c.set_source(self.eng.trend)
        self.charts.append(c)
        return c

    def refresh_charts(self):
        for c in self.charts:
            c.refresh(self.eng.t)

    def refresh(self):
        self.refresh_charts()


# =========================================================================== overview
class OverviewPanel(Panel):
    title = "OVERVIEW"

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        cfg = engine.cfg
        mk = self._mk
        charts = [
            mk("Plasma current", "MA", [("ip", "Ip", 0), ("ip_ref", "ref", REF)], ymin=0),
            mk("Line-average density", "1e20/m3", [("nbar", "ne", 0), ("ne_ref", "ref", REF), ("n_gw", "nGW", LIMIT)], ymin=0),
            mk("Central temperatures", "keV", [("te0", "Te0", 0), ("ti0", "Ti0", 1), ("te_ped", "Te,ped", 2)], ymin=0),
            mk("Stored thermal energy", "MJ", [("w_th", "W", 0)], ymin=0),
            mk("Fusion power", "MW", [("p_fus", "Pfus", 0), ("p_alpha", "Palpha", 1), ("pfus_ref", "ref", REF)], ymin=0),
            mk("Heating and losses", "MW", [("p_aux", "Paux", 0), ("p_ohm", "Pohm", 1), ("p_rad", "Prad", 2),
                                            ("p_sep", "Psep", 3), ("p_lh", "PLH", REF)], ymin=0),
            mk("Normalised beta", "-", [("beta_n", "betaN", 0)], ymin=0, limits=[(cfg.machine.beta_n_limit, "limit")]),
            mk("Edge safety factor q95", "-", [("q95", "q95", 0)], ymin=0, limits=[(2.0, "q95 = 2")]),
            mk("Divertor peak heat flux", "MW/m2", [("q_div", "qdiv", 0), ("q_div_ref", "ref", REF)], ymin=0,
               limits=[(cfg.blanket.divertor_q_limit, "design limit")]),
            mk("D-alpha (ELM monitor)", "a.u.", [("halpha", "Dalpha", 0)], ymin=0),
        ]
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addWidget(_grid(charts, 2))


# =========================================================================== profiles
class ProfilesPanel(Panel):
    title = "PROFILES"

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        self.p_t = XYPlot("Temperature", "rho", "keV", xrange=(0, 1), yrange=(0, None))
        self.p_n = XYPlot("Electron density", "rho", "1e20/m3", xrange=(0, 1), yrange=(0, None))
        self.p_q = XYPlot("Safety factor", "rho", "-", xrange=(0, 1), yrange=(0, None))
        self.p_p = XYPlot("Power densities", "rho", "MW/m3", xrange=(0, 1), yrange=(0, None))
        self.p_chi = XYPlot("Heat diffusivity", "rho", "m2/s", xrange=(0, 1), yrange=(0, None))
        self.p_f = XYPlot("Fusion power density", "rho", "MW/m3", xrange=(0, 1), yrange=(0, None))
        self.plots = [self.p_t, self.p_n, self.p_q, self.p_p, self.p_chi, self.p_f]
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.addWidget(_grid(self.plots, 3))
        self._ts_t = 0.0
        self._ts = None

    def refresh(self):
        pl = self.eng.plasma
        if pl is None or not pl.alive or not pl.profiles:
            for p in self.plots:
                p.set_data([])
            return
        pr = pl.profiles
        r = pr["rho"]
        # Thomson scattering: 20 chords, refreshed at 20 Hz equivalent, with 5% noise
        if self._ts is None or self.eng.t - self._ts_t >= 0.05:
            self._ts_t = self.eng.t
            rho_ts = np.linspace(0.04, 0.98, 20)
            rng = np.random.default_rng(int(self.eng.t * 100) & 0xFFFFFFFF)
            te_ts = np.interp(rho_ts, r, pr["te"]) * (1 + 0.05 * rng.standard_normal(20))
            ne_ts = np.interp(rho_ts, r, pr["ne"]) * (1 + 0.04 * rng.standard_normal(20))
            self._ts = (rho_ts, te_ts, ne_ts)
        rho_ts, te_ts, ne_ts = self._ts
        self.p_t.set_data([
            dict(label="Te", x=r, y=pr["te"], kind=0),
            dict(label="Ti", x=r, y=pr["ti"], kind=1),
            dict(label="Te Thomson", x=rho_ts, y=te_ts, kind=0, markers=True, markers_only=True),
        ])
        self.p_n.set_data([
            dict(label="ne", x=r, y=pr["ne"], kind=0),
            dict(label="ne Thomson", x=rho_ts, y=ne_ts, kind=0, markers=True, markers_only=True),
        ])
        q = pr["q"]
        curves = [dict(label="q", x=r, y=q, kind=0)]
        for qv, lab in ((1.0, "q = 1"), (1.5, "q = 3/2"), (2.0, "q = 2/1")):
            curves.append(dict(label=lab, x=np.array([0, 1]), y=np.array([qv, qv]), kind=REF, legend=False,
                               text=lab, text_at=-1))
        self.p_q.set_data(curves)
        self.p_p.set_data([
            dict(label="alpha", x=r, y=pr["p_alpha"], kind=0),
            dict(label="aux", x=r, y=pr["p_aux"], kind=1),
            dict(label="ohmic", x=r, y=pr["p_ohm"], kind=2),
            dict(label="radiation", x=r, y=pr["p_rad"], kind=3),
        ])
        self.p_chi.set_data([
            dict(label="chi_e", x=r, y=pr["chi_e"], kind=0),
            dict(label="chi_i", x=r, y=pr["chi_i"], kind=1),
        ])
        self.p_f.set_data([dict(label="pfus", x=r, y=pr["p_fus"], kind=0)])


# =========================================================================== equilibrium
class EquilibriumPanel(Panel):
    title = "EQUILIBRIUM"

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        self.xs = CrossSection(engine.cfg)
        self.table = KVTable()
        self.vs = MarginBar("Vertical stability", "", -0.1, 0.5, warn=0.05, trip=0.0, invert=True)
        right = QWidget()
        rl = QVBoxLayout(right)
        rl.setContentsMargins(0, 0, 0, 0)
        rl.addWidget(self.table)
        rl.addWidget(self.vs)
        sp = QSplitter(Qt.Horizontal)
        sp.addWidget(self.xs)
        sp.addWidget(right)
        sp.setSizes([600, 380])
        lay = QVBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        lay.addWidget(sp)

    def set_engine(self, engine):
        super().set_engine(engine)
        self.xs.set_cfg(engine.cfg)

    def refresh(self):
        e = self.eng
        m = e.cfg.machine
        v = e.v
        pl = e.plasma
        alive = pl is not None and pl.alive and bool(pl.profiles)
        if alive:
            o = pl.out
            shift = m.a ** 2 / (2 * m.R0) * (o.get("beta_p", 0.0) + o.get("li", 0.85) / 2)
            qs = {"q=1": o.get("rho_q1") or None, "q=3/2": o.get("rho_q32") or None, "q=2": o.get("rho_q21") or None}
            self.xs.set_state(dict(alive=True, te=pl.profiles["te"], rho=pl.profiles["rho"], shift=shift,
                                   kappa=m.kappa, delta=m.delta, q_surfaces=qs, rho_ec=e.ecrh.rho, p_ec=e.ecrh.p,
                                   mode=o.get("mode", "")))
        else:
            self.xs.set_state(dict(alive=False))
        from ..physics import geometry as geo
        vol = geo.plasma_volume(m.R0, m.a, m.kappa, m.delta)
        rows = [
            ("GEOMETRY", "", ""),
            ("Major radius R0", f1(m.R0, 3), "m"),
            ("Minor radius a", f1(m.a, 3), "m"),
            ("Aspect ratio", f1(m.R0 / m.a, 2), "-"),
            ("Elongation kappa95", f1(m.kappa, 3), "-"),
            ("Triangularity delta95", f1(m.delta, 3), "-"),
            ("Plasma volume", f1(vol, 1), "m3"),
            ("Plasma surface", f1(geo.plasma_surface(m.R0, m.a, m.kappa), 1), "m2"),
            ("Toroidal field B0", f1(v.get("b0", 0), 2), "T"),
            ("CURRENT", "", ""),
            ("Plasma current", f1(v.get("ip", 0), 3), "MA"),
            ("q95", f1(v.get("q95", 0), 2), "-"),
            ("q0", f1(v.get("q0", 0), 2), "-"),
            ("Internal inductance li(3)", f1(v.get("li", 0), 3), "-"),
            ("Plasma inductance", f1(v.get("lp", 0) * 1e6, 2), "uH"),
            ("Loop voltage", f1(v.get("v_loop", 0), 3), "V"),
            ("Bootstrap current", f1(v.get("i_bs", 0), 2), "MA"),
            ("NB driven current", f1(v.get("i_nbcd", 0), 2), "MA"),
            ("EC driven current", f1(v.get("i_eccd", 0), 2), "MA"),
            ("Non-inductive fraction", f1(v.get("f_ni", 0), 3), "-"),
            ("RATIONAL SURFACES", "", ""),
            ("rho(q=1)", f1(v.get("rho_q1", 0), 3), "-"),
            ("rho(q=3/2)", f1(v.get("rho_q32", 0), 3), "-"),
            ("rho(q=2)", f1(v.get("rho_q21", 0), 3), "-"),
            ("BETA", "", ""),
            ("beta_t", f1(v.get("beta_t", 0), 3), "%"),
            ("beta_p", f1(v.get("beta_p", 0), 3), "-"),
            ("beta_N", f1(v.get("beta_n", 0), 3), "%mT/MA"),
            ("VERTICAL STABILITY", "", ""),
            ("Elongation limit kappa_lim", f1(v.get("kappa_lim", 0), 3), "-"),
            ("VS margin", f1(v.get("vs_margin", 0), 3), "-"),
            ("VS power supply", "AVAILABLE" if v.get("vs_ok", True) else "FAULT", "",),
        ]
        self.table.set_rows(rows)
        self.vs.set_value(v.get("vs_margin", 0.0) if alive else None)


# =========================================================================== PCS
class PCSPanel(Panel):
    title = "PULSE / PCS"
    programme_changed = Signal()

    PROG = [
        ("ip_flattop", "Flat-top plasma current", "MA", 0.5, 30.0, 0.1, 2),
        ("ip_ramp_rate", "Current ramp-up rate", "MA/s", 0.05, 5.0, 0.05, 2),
        ("ip_rampdown_rate", "Current ramp-down rate", "MA/s", 0.05, 5.0, 0.05, 2),
        ("flattop", "Flat-top duration", "s", 1.0, 36000.0, 10.0, 0),
        ("density_fg", "Density (Greenwald fraction)", "-", 0.2, 1.2, 0.01, 2),
        ("tritium_frac", "Tritium fraction", "-", 0.0, 1.0, 0.05, 2),
        ("nbi", "NBI power request", "MW", 0.0, 200.0, 1.0, 1),
        ("ecrh", "ECRH power request", "MW", 0.0, 200.0, 1.0, 1),
        ("icrh", "ICRH power request", "MW", 0.0, 200.0, 1.0, 1),
        ("ecrh_rho", "ECRH deposition rho", "-", 0.0, 0.9, 0.01, 2),
        ("heating_at", "Heating start (fraction of Ip)", "-", 0.1, 1.0, 0.05, 2),
        ("q_div_target", "Divertor heat flux setpoint", "MW/m2", 1.0, 30.0, 0.5, 1),
        ("pfus_target", "Fusion power setpoint", "MW", 1.0, 5000.0, 10.0, 0),
    ]

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        # programme editor
        g1 = QGroupBox("Pulse programme (applies live; Ip / timing take effect from the next phase)")
        f = QFormLayout(g1)
        f.setLabelAlignment(Qt.AlignLeft)
        self.spins = {}
        for key, lab, unit, lo, hi, step, dec in self.PROG:
            s = QDoubleSpinBox()
            s.setRange(lo, hi)
            s.setSingleStep(step)
            s.setDecimals(dec)
            s.setSuffix(f"  {unit}")
            s.setKeyboardTracking(False)
            s.setFont(theme.mono_font(8.5))
            s.valueChanged.connect(lambda val, k=key: self._set_prog(k, val))
            self.spins[key] = s
            f.addRow(lab, s)
        self.cb_fuel = QComboBox()
        self.cb_fuel.addItems(["gas", "pellet", "mixed"])
        self.cb_fuel.currentTextChanged.connect(lambda t: self._set_prog("fuel_mode", t))
        f.addRow("Core fuelling", self.cb_fuel)
        self.cb_seed = QComboBox()
        self.cb_seed.addItems(list(SEED_SPECIES))
        self.cb_seed.currentTextChanged.connect(self._set_species)
        f.addRow("Seed impurity", self.cb_seed)
        self.ck_seed = QCheckBox("Divertor seeding control (QDIV)")
        self.ck_seed.toggled.connect(lambda b: self._set_prog("seeding", b))
        f.addRow(self.ck_seed)
        self.ck_pfus = QCheckBox("Fusion power control (PFUS)")
        self.ck_pfus.toggled.connect(lambda b: self._set_prog("pfus_control", b))
        f.addRow(self.ck_pfus)
        self.ck_rmp = QCheckBox("ELM suppression coils (RMP)")
        self.ck_rmp.toggled.connect(lambda b: self._set_prog("rmp", b))
        f.addRow(self.ck_rmp)
        lay.addWidget(g1, 2)

        mid = QVBoxLayout()
        g2 = QGroupBox("Feedback loops")
        gl = QVBoxLayout(g2)
        self.loops = QTableWidget(0, 10)
        self.loops.setHorizontalHeaderLabels(["Tag", "Description", "Mode", "Active", "SP", "PV", "OUT",
                                              "Kp", "Ki", "MAN out"])
        self.loops.verticalHeader().setVisible(False)
        self.loops.verticalHeader().setDefaultSectionSize(22)
        self.loops.setFont(theme.mono_font(8.5))
        self.loops.setSelectionMode(QAbstractItemView.NoSelection)
        hh = self.loops.horizontalHeader()
        hh.setSectionResizeMode(QHeaderView.ResizeToContents)
        hh.setSectionResizeMode(1, QHeaderView.Stretch)
        gl.addWidget(self.loops)
        mid.addWidget(g2, 3)
        self._build_loops()

        g3 = QGroupBox("Supervisory control")
        sl = QGridLayout(g3)
        self.ck_ntm = QCheckBox("NTM suppression by ECCD (steer to q = m/n)")
        self.ck_saw = QCheckBox("Sawtooth pacing by ECCD at q = 1")
        self.ck_dms = QCheckBox("DMS armed")
        self.ck_dms_auto = QCheckBox("DMS auto-fire on predictor")
        self.sp_dms = QDoubleSpinBox()
        self.sp_dms.setRange(0.3, 1.0)
        self.sp_dms.setSingleStep(0.05)
        self.sp_dms.setDecimals(2)
        self.ck_ntm.toggled.connect(lambda b: setattr(self.eng.pcs, "ntm_control", b))
        self.ck_saw.toggled.connect(lambda b: setattr(self.eng.pcs, "saw_control", b))
        self.ck_dms.toggled.connect(lambda b: self.eng.cmd_dms_arm(b) if b != self.eng.pcs.dms_armed else None)
        self.ck_dms_auto.toggled.connect(lambda b: setattr(self.eng.pcs, "dms_auto", b))
        self.sp_dms.valueChanged.connect(lambda x: setattr(self.eng.pcs, "dms_threshold", x))
        sl.addWidget(self.ck_ntm, 0, 0, 1, 2)
        sl.addWidget(self.ck_saw, 1, 0, 1, 2)
        sl.addWidget(self.ck_dms, 2, 0)
        sl.addWidget(self.ck_dms_auto, 2, 1)
        sl.addWidget(QLabel("DMS predictor threshold"), 3, 0)
        sl.addWidget(self.sp_dms, 3, 1)
        mid.addWidget(g3)

        g4 = QGroupBox("Pre-pulse checklist")
        cl = QVBoxLayout(g4)
        self.checks = KVTable(headers=("Check", "", ""), state_col=True)
        self.checks.setColumnHidden(1, True)
        self.checks.setColumnHidden(2, True)
        cl.addWidget(self.checks)
        mid.addWidget(g4, 2)
        w = QWidget()
        w.setLayout(mid)
        lay.addWidget(w, 3)
        self.load_from_engine()

    # ---------------------------------------------------------------- loops table
    def _build_loops(self):
        loops = self.eng.pcs.loops
        self.loops.setRowCount(len(loops))
        self._loop_widgets = {}
        for i, (tag, lp) in enumerate(loops.items()):
            self.loops.setItem(i, 0, QTableWidgetItem(tag))
            self.loops.setItem(i, 1, QTableWidgetItem(lp.description))
            cb = QComboBox()
            cb.addItems(["AUTO", "MAN"])
            cb.setCurrentText(lp.mode)
            cb.currentTextChanged.connect(lambda t, tg=tag: self._set_mode(tg, t))
            self.loops.setCellWidget(i, 2, cb)
            for c in (3, 4, 5, 6):
                it = QTableWidgetItem("")
                it.setTextAlignment(Qt.AlignRight | Qt.AlignVCenter)
                it.setFlags(it.flags() & ~Qt.ItemIsEditable)
                self.loops.setItem(i, c, it)
            kp = QDoubleSpinBox()
            kp.setDecimals(4)
            kp.setRange(0, 1e9)
            kp.setValue(lp.kp)
            kp.setKeyboardTracking(False)
            kp.valueChanged.connect(lambda x, tg=tag: setattr(self.eng.pcs.loops[tg], "kp", x))
            ki = QDoubleSpinBox()
            ki.setDecimals(4)
            ki.setRange(0, 1e9)
            ki.setValue(lp.ki)
            ki.setKeyboardTracking(False)
            ki.valueChanged.connect(lambda x, tg=tag: setattr(self.eng.pcs.loops[tg], "ki", x))
            man = QDoubleSpinBox()
            man.setDecimals(3)
            man.setRange(lp.out_min, lp.out_max)
            man.setKeyboardTracking(False)
            man.valueChanged.connect(lambda x, tg=tag: setattr(self.eng.pcs.loops[tg], "man_out", x))
            self.loops.setCellWidget(i, 7, kp)
            self.loops.setCellWidget(i, 8, ki)
            self.loops.setCellWidget(i, 9, man)
            self._loop_widgets[tag] = (cb, kp, ki, man)

    def _set_mode(self, tag, mode):
        lp = self.eng.pcs.loops[tag]
        if mode == "MAN" and lp.mode != "MAN":
            lp.man_out = lp.out            # bumpless transfer
            self._loop_widgets[tag][3].setValue(lp.out)
        lp.mode = mode
        self.eng.log.add(self.eng.t, "INFO", "PCS", f"loop {tag} -> {mode}")

    def _set_prog(self, key, val):
        if self._loading:
            return
        setattr(self.eng.cfg.pulse, key, val)
        if key == "pfus_target":
            self.eng.refs["pfus"] = val
        elif key == "q_div_target":
            self.eng.refs["q_div"] = val
        elif key == "tritium_frac":
            self.eng.refs["ft"] = val
        elif key == "ecrh_rho":
            self.eng.ecrh.rho_target = val
        elif key == "pfus_control" and not val:
            self.eng.pcs.loops["PFUS"].active = False
        self.eng.log.add(self.eng.t, "INFO", "PCS", f"programme: {key} = {val}")

    def _set_species(self, sp):
        if self._loading:
            return
        self.eng.cfg.pulse.seed_species = sp
        self.eng.fuel.seed_species = sp
        self.eng.log.add(self.eng.t, "INFO", "PCS", f"seed impurity species set to {sp}")

    def load_from_engine(self):
        self._loading = True
        p = self.eng.cfg.pulse
        for key, s in self.spins.items():
            s.setValue(getattr(p, key))
        self.cb_fuel.setCurrentText(p.fuel_mode)
        self.cb_seed.setCurrentText(p.seed_species)
        self.ck_seed.setChecked(p.seeding)
        self.ck_pfus.setChecked(p.pfus_control)
        self.ck_rmp.setChecked(p.rmp)
        pcs = self.eng.pcs
        self.ck_ntm.setChecked(pcs.ntm_control)
        self.ck_saw.setChecked(pcs.saw_control)
        self.ck_dms.setChecked(pcs.dms_armed)
        self.ck_dms_auto.setChecked(pcs.dms_auto)
        self.sp_dms.setValue(pcs.dms_threshold)
        self._loading = False

    def set_engine(self, engine):
        super().set_engine(engine)
        self._build_loops()
        self.load_from_engine()

    def refresh(self):
        for i, (tag, lp) in enumerate(self.eng.pcs.loops.items()):
            vals = ("YES" if lp.active else "no", fmt_val(lp.sp), fmt_val(lp.pv), fmt_val(lp.out))
            for c, txt in zip((3, 4, 5, 6), vals):
                it = self.loops.item(i, c)
                if it.text() != txt:
                    it.setText(txt)
            cb = self._loop_widgets[tag][0]
            if cb.currentText() != lp.mode:
                cb.blockSignals(True)
                cb.setCurrentText(lp.mode)
                cb.blockSignals(False)
        rows = [(name, "", "", "OK" if ok else "TRIP") for name, ok in self.eng.precheck()]
        self.checks.set_rows(rows)
        if self.ck_dms.isChecked() != self.eng.pcs.dms_armed:
            self.ck_dms.blockSignals(True)
            self.ck_dms.setChecked(self.eng.pcs.dms_armed)
            self.ck_dms.blockSignals(False)


# =========================================================================== H&CD
class HeatingPanel(Panel):
    title = "H&CD"

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        top = QHBoxLayout()
        self.boxes = {}
        for key, name in (("nbi", "Neutral beam injection"), ("ecrh", "Electron cyclotron"), ("icrh", "Ion cyclotron")):
            g = QGroupBox(name)
            gl = QVBoxLayout(g)
            st = StateLabel()
            tab = KVTable()
            row = QHBoxLayout()
            en = QCheckBox("Enabled")
            man = QCheckBox("Manual")
            sp = QDoubleSpinBox()
            sp.setRange(0, 500)
            sp.setSuffix(" MW")
            sp.setKeyboardTracking(False)
            rst = QPushButton("Reset trip")
            en.toggled.connect(lambda b, k=key: setattr(self._sys(k), "enabled", b))
            man.toggled.connect(lambda b, k=key: setattr(self._sys(k), "manual", b))
            sp.valueChanged.connect(lambda x, k=key: setattr(self._sys(k), "p_manual", x))
            rst.clicked.connect(lambda _=False, k=key: self._reset(k))
            row.addWidget(en)
            row.addWidget(man)
            row.addWidget(sp)
            row.addWidget(rst)
            gl.addWidget(st)
            gl.addWidget(tab)
            gl.addLayout(row)
            if key == "ecrh":
                r2 = QHBoxLayout()
                r2.addWidget(QLabel("Mirror target rho"))
                self.rho = QDoubleSpinBox()
                self.rho.setRange(0.0, 0.9)
                self.rho.setSingleStep(0.02)
                self.rho.setKeyboardTracking(False)
                self.rho.valueChanged.connect(lambda x: setattr(self.eng.ecrh, "rho_target", x))
                r2.addWidget(self.rho)
                gl.addLayout(r2)
            top.addWidget(g)
            self.boxes[key] = (st, tab, en, man, sp)
        lay.addLayout(top, 3)
        charts = [
            self._mk("Injected power", "MW", [("p_nbi", "NBI", 0), ("p_ec", "ECRH", 1), ("p_ic", "ICRH", 2)], ymin=0),
            self._mk("ECRH deposition", "rho", [("rho_ec", "rho_EC", 0)], ymin=0, ymax=1),
            self._mk("Driven current fraction", "-", [("f_ni", "f_NI", 0)], ymin=0),
        ]
        lay.addWidget(_grid(charts, 3), 2)
        self.sync_controls()

    def _sys(self, k):
        return getattr(self.eng, k)

    def _reset(self, k):
        s = self._sys(k)
        if s.state == "TRIPPED":
            s.trip_timer = 0.0
            self.eng.log.add(self.eng.t, "INFO", "H&CD", f"{k.upper()} trip reset by operator")

    def sync_controls(self):
        for k, (st, tab, en, man, sp) in self.boxes.items():
            s = self._sys(k)
            for wdg, val in ((en, s.enabled), (man, s.manual)):
                wdg.blockSignals(True)
                wdg.setChecked(val)
                wdg.blockSignals(False)
            sp.blockSignals(True)
            sp.setRange(0, max(s.p_max, 0.0))
            sp.setValue(s.p_manual)
            sp.blockSignals(False)
        self.rho.blockSignals(True)
        self.rho.setValue(self.eng.ecrh.rho_target)
        self.rho.blockSignals(False)

    def set_engine(self, engine):
        super().set_engine(engine)
        self.sync_controls()

    def refresh(self):
        self.refresh_charts()
        e = self.eng
        v = e.v
        for k, (st, tab, en, man, sp) in self.boxes.items():
            s = self._sys(k)
            lvl = {"TRIPPED": "TRIP", "OFF": "OK"}.get(s.state, "OK")
            st.set_state(s.state + (f": {s.trip_reason}" if s.state == "TRIPPED" else ""), lvl)
            rows = [
                ("Installed power", f1(s.p_max, 1), "MW"),
                ("Units in service", f"{s.units_ok}/{s.units}", ""),
                ("Available power", f1(s.available, 1), "MW"),
                ("Requested power", f1(s.p_request if not s.manual else s.p_manual, 1), "MW"),
                ("Delivered power", f1(s.p, 2), "MW"),
                ("Wall-plug power", f1(s.wallplug(), 1), "MWe"),
                ("Energy this pulse", f1(s.energy, 0), "MJ"),
                ("Trips (total)", str(s.trip_count), ""),
            ]
            if k == "nbi":
                rows += [("Beam energy", f1(s.energy_kev, 0), "keV"),
                         ("Shine-through", f1(v.get("shine", 0) * 100, 2), "%"),
                         ("Shine-through interlock", f1(s.shine_limit * 100, 1), "%"),
                         ("Deposition peak rho", f1(v.get("rho_nb", 0), 2), "-"),
                         ("NB driven current", f1(v.get("i_nbcd", 0), 2), "MA")]
            elif k == "ecrh":
                rows += [("Frequency", f1(s.freq, 0), "GHz"),
                         ("Deposition rho (actual)", f1(s.rho, 3), "-"),
                         ("PCS steering", "NTM/SAW" if s.rho_auto is not None else "programme", ""),
                         ("Single-pass absorption", f1(v.get("ec_absorb", 0) * 100, 1), "%"),
                         ("EC driven current", f1(v.get("i_eccd", 0), 3), "MA")]
            else:
                rows += [("Antenna coupling", f1(v.get("ic_coupling", 0) * 100, 1), "%")]
            tab.set_rows(rows)


# =========================================================================== fuelling & exhaust
class FuellingPanel(Panel):
    title = "FUELLING & EXHAUST"

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        left = QVBoxLayout()
        self.t_fuel = KVTable()
        self.t_div = KVTable(state_col=True)
        g1 = QGroupBox("Fuelling and pumping")
        QVBoxLayout(g1).addWidget(self.t_fuel)
        g2 = QGroupBox("Divertor")
        QVBoxLayout(g2).addWidget(self.t_div)
        left.addWidget(g1)
        left.addWidget(g2)
        lw = QWidget()
        lw.setLayout(left)
        lw.setMinimumWidth(360)
        lay.addWidget(lw, 2)
        mk = self._mk
        cfg = engine.cfg
        charts = [
            mk("Gas injection", "Pa m3/s", [("gas", "D2+T2", 0)], ymin=0),
            mk("Pellet frequency", "Hz", [("pellet_hz", "pellets", 0)], ymin=0),
            mk("Impurity seeding", "1e20/s", [("seed", "seed", 0)], ymin=0),
            mk("Divertor radiated fraction", "-", [("f_rad_div", "f_rad", 0)], ymin=0, ymax=1),
            mk("Target surface temperature", "C", [("t_surf", "T_surf", 0)], ymin=0,
               limits=[(1300.0, "recrystallisation"), (3420.0, "W melting")]),
            mk("Effective charge", "-", [("zeff", "Zeff", 0)], ymin=1),
            mk("Tungsten concentration", "1e-5", [("c_w", "c_W", 0)], ymin=0, scale=1e5, limits=[(3.0, "accumulation")]),
            mk("Helium ash concentration", "%", [("c_he", "c_He", 0)], ymin=0, scale=100.0),
        ]
        lay.addWidget(_grid(charts, 2), 3)

    def refresh(self):
        self.refresh_charts()
        e, v = self.eng, self.eng.v
        f = e.fuel
        rows = [
            ("D2 valve flow", f1(f.d2.q, 2), "Pa m3/s"),
            ("D2 valve state", "FAILED OPEN" if f.d2.stuck_open else "normal", ""),
            ("T2 valve flow", f1(f.t2.q, 2), "Pa m3/s"),
            ("Pellet injector", "JAMMED" if f.pellets.jammed else ("FIRING" if f.pellets.freq > 0 else "ready"), ""),
            ("Pellet frequency", f1(f.pellets.freq, 1), "Hz"),
            ("Pellet size", f1(f.pellets.size, 1), "1e20"),
            ("Seed species", f.seed_species, ""),
            ("Seed rate", f1(v.get("seed", 0), 3), "1e20/s"),
            ("Pumping (relative)", f1(f.pump, 2), "-"),
            ("Particle outflux", f1(v.get("gamma_out", 0), 1), "1e20/s"),
            ("Fuelling rate (ionised)", f1(v.get("fuel_in", 0), 1), "1e20/s"),
            ("Tritium fraction", f1(v.get("f_t", 0), 3), "-"),
            ("Separatrix density", f1(v.get("n_sep", 0), 3), "1e20/m3"),
            ("Greenwald fraction", f1(v.get("fg", 0), 3), "-"),
        ]
        self.t_fuel.set_rows(rows)
        lim = e.cfg.blanket.divertor_q_limit
        q = v.get("q_div", 0)
        rows = [
            ("Power across separatrix", f1(v.get("p_sep", 0), 1), "MW", ""),
            ("Heat flux width lambda_q", f1(v.get("lambda_q", 0) * 1000, 2), "mm", ""),
            ("Wetted area", f1(v.get("a_wet", 0), 2), "m2", ""),
            ("Divertor radiated fraction", f1(v.get("f_rad_div", 0), 3), "-", ""),
            ("Peak heat flux", f1(q, 2), "MW/m2", "TRIP" if q > lim else ("WARN" if q > 0.8 * lim else "OK")),
            ("Target electron temperature", f1(v.get("te_target", 0), 1), "eV", ""),
            ("Detachment state", v.get("detach", "-"), "", ""),
            ("Surface temperature", f1(v.get("t_surf", 0), 0), "C",
             "TRIP" if v.get("t_surf", 0) > 3420 else ("WARN" if v.get("t_surf", 0) > 1300 else "OK")),
            ("Last ELM heat impact", f1(v.get("elm_hif", 0), 1), "MJ/m2/s^0.5",
             "WARN" if v.get("elm_hif", 0) > 40 else "OK"),
            ("Erosion (accumulated)", f1(e.div.erosion, 2), "um", ""),
            ("Melt events", str(e.div.melt_events), "", ""),
            ("MARFE", "YES" if e.div.marfe else "no", "", "WARN" if e.div.marfe else "OK"),
        ]
        self.t_div.set_rows(rows)


# =========================================================================== magnets
class MagnetsPanel(Panel):
    title = "MAGNETS & CRYO"
    command = Signal(str)

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        left = QVBoxLayout()
        self.state = StateLabel()
        left.addWidget(self.state)
        row = QHBoxLayout()
        b1 = QPushButton("Energise TF")
        b2 = QPushButton("De-energise TF")
        b1.clicked.connect(lambda: self.command.emit("tf_energise"))
        b2.clicked.connect(lambda: self.command.emit("tf_deenergise"))
        row.addWidget(b1)
        row.addWidget(b2)
        left.addLayout(row)
        self.table = KVTable(state_col=True)
        left.addWidget(self.table)
        self.cs = MarginBar("CS flux remaining", "%", 0, 100, warn=10, trip=6, invert=True)
        self.margin = MarginBar("TF temperature margin", "K", 0, 10, warn=1.0, trip=0.3, invert=True)
        left.addWidget(self.cs)
        left.addWidget(self.margin)
        lw = QWidget()
        lw.setLayout(left)
        lw.setMinimumWidth(380)
        lay.addWidget(lw, 2)
        mk = self._mk
        charts = [
            mk("Toroidal field", "T", [("b0", "B0", 0)], ymin=0),
            mk("CS flux remaining", "%", [("cs_frac", "CS", 0)], ymin=0, ymax=100, scale=100.0),
            mk("CS loop voltage", "V", [("v_cs", "Vcs", 0)]),
            mk("TF winding temperature", "K", [("tf_temp", "T_TF", 0)]),
            mk("TF temperature margin", "K", [("tf_margin", "margin", 0)], ymin=0, limits=[(1.0, "minimum")]),
            mk("Cryoplant load", "kW", [("cryo_load", "load", 0)], ymin=0),
        ]
        lay.addWidget(_grid(charts, 2), 3)

    def refresh(self):
        self.refresh_charts()
        e, v = self.eng, self.eng.v
        mg = e.mag
        mc = e.cfg.magnets
        lvl = {"FAST DISCHARGE": "TRIP", "QUENCH RECOVERY": "WARN"}.get(mg.tf_state, "OK")
        self.state.set_state(f"TF: {mg.tf_state}", lvl)
        cap = v.get("cryo_cap", 0)
        rows = [
            ("TOROIDAL FIELD", "", "", ""),
            ("Conductor", mc.tf_type, "", ""),
            ("Field on axis", f1(mg.b0, 3), "T", ""),
            ("Field fraction", f1(mg.tf_frac * 100, 1), "%", ""),
            ("Stored energy", f1(mc.tf_stored_energy * mg.tf_frac ** 2, 2), "GJ", ""),
            ("Winding temperature", f1(mg.tf_temp, 2), "K", ""),
            ("Current-sharing temperature", f1(mc.tf_tcs, 2), "K", ""),
            ("Temperature margin", f1(mg.tf_margin, 2), "K",
             "TRIP" if mg.tf_margin < 0.3 else ("WARN" if mg.tf_margin < 1.0 else "OK")),
            ("Quenches", str(mg.quench_count), "", ""),
            ("CENTRAL SOLENOID", "", "", ""),
            ("Flux swing (usable)", f1(mg.cs_flux_total, 1), "Wb", ""),
            ("Flux remaining", f1(mg.cs_remaining, 2), "Wb", ""),
            ("Loop voltage applied", f1(e.v_cs, 3), "V", ""),
            ("Vertical stability supply", "AVAILABLE" if mg.vs_ok else "FAULT", "", "OK" if mg.vs_ok else "TRIP"),
            ("CRYOPLANT", "", "", ""),
            ("Heat load", f1(v.get("cryo_load", 0), 2), "kW", "WARN" if v.get("cryo_load", 0) > cap else "OK"),
            ("Capacity available", f1(cap, 2), "kW", "WARN" if mg.cryo_avail < 1 else "OK"),
            ("Nuclear heating share", f1(mc.nuclear_heating * v.get("p_neut", 0), 2), "kW", ""),
        ]
        self.table.set_rows(rows)
        self.cs.set_value(mg.cs_frac * 100)
        self.margin.set_value(mg.tf_margin)


# =========================================================================== power plant
class PlantPanel(Panel):
    title = "POWER PLANT"

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        left = QVBoxLayout()
        self.flow = KVTable()
        self.trit = KVTable(state_col=True)
        self.health = [MarginBar(n, "%", 0, 100, warn=50, trip=20, invert=True)
                       for n in ("First wall", "Divertor", "Vacuum vessel", "TF coils")]
        g1 = QGroupBox("Power balance")
        QVBoxLayout(g1).addWidget(self.flow)
        g2 = QGroupBox("Tritium fuel cycle")
        QVBoxLayout(g2).addWidget(self.trit)
        g3 = QGroupBox("Component health")
        hl = QVBoxLayout(g3)
        for b in self.health:
            hl.addWidget(b)
        self.dmg = QLabel()
        self.dmg.setFont(theme.mono_font(8))
        hl.addWidget(self.dmg)
        left.addWidget(g1, 3)
        left.addWidget(g2, 2)
        left.addWidget(g3)
        lw = QWidget()
        lw.setLayout(left)
        lw.setMinimumWidth(400)
        lay.addWidget(lw, 2)
        mk = self._mk
        charts = [
            mk("Electrical power", "MWe", [("p_gross", "gross", 0), ("p_recirc", "recirc", 1), ("p_net", "net", 2)]),
            mk("Thermal power to coolant", "MWth", [("p_th", "P_th", 0)], ymin=0),
            mk("Primary coolant outlet", "C", [("t_out", "T_out", 0)]),
            mk("Tritium storage", "g", [("t_storage", "storage", 0)]),
            mk("Neutron power", "MW", [("p_neut", "P_n", 0)], ymin=0),
            mk("Physics gain Q", "-", [("q_plasma", "Q", 0)], ymin=0),
        ]
        lay.addWidget(_grid(charts, 2), 3)

    def refresh(self):
        self.refresh_charts()
        e, v = self.eng, self.eng.v
        b = e.cfg.blanket
        rc = v.get("recirc", {})
        rows = [
            ("PLASMA", "", ""),
            ("Fusion power", f1(v.get("p_fus", 0), 1), "MW"),
            ("  neutrons", f1(v.get("p_neut", 0), 1), "MW"),
            ("  alpha particles", f1(v.get("p_alpha", 0), 1), "MW"),
            ("Auxiliary heating", f1(v.get("p_aux", 0), 1), "MW"),
            ("Physics gain Q", f1(v.get("q_plasma", 0), 2), "-"),
            ("Neutron wall load", f1(v.get("nwl", 0), 3), "MW/m2"),
            ("THERMAL", "", ""),
            ("Blanket energy multiplication", f1(b.multiplication, 2), "-"),
            ("Thermal power to coolant", f1(v.get("p_th", 0), 1), "MWth"),
            ("Coolant", b.coolant, ""),
            ("Inlet / outlet temperature", f"{v.get('t_in', 0):.0f} / {v.get('t_out', 0):.0f}", "C"),
            ("Coolant flow", f1(v.get("flow_frac", 1) * 100, 0), "%"),
            ("ELECTRICAL", "", ""),
            ("Turbine-generator", v.get("turbine", "-"), ""),
            ("Gross electric", f1(v.get("p_gross", 0), 1), "MWe"),
            ("  H&CD systems", f1(rc.get("hcd", 0), 1), "MWe"),
            ("  cryoplant", f1(rc.get("cryo", 0), 1), "MWe"),
            ("  magnet power supplies", f1(rc.get("magnets", 0), 1), "MWe"),
            ("  coolant pumps", f1(rc.get("pumps", 0), 1), "MWe"),
            ("  tritium plant", f1(rc.get("tritium", 0), 1), "MWe"),
            ("  site base load", f1(rc.get("base", 0), 1), "MWe"),
            ("Recirculating total", f1(v.get("p_recirc", 0), 1), "MWe"),
            ("Net electric", f1(v.get("p_net", 0), 1), "MWe"),
            ("Engineering gain Q_eng", f1(v.get("q_eng", 0), 3), "-"),
            ("Gross energy (session)", f1(e.pht.e_gross, 2), "MWh"),
        ]
        self.flow.set_rows(rows)
        t = e.trit
        s = e.cfg.site
        rows = [
            ("Storage", f1(t.storage, 2), "g", "WARN" if t.storage < 100 else "OK"),
            ("In-vessel retained", f1(t.in_vessel, 3), "g", "WARN" if t.in_vessel > 0.8 * s.t_invessel_limit else "OK"),
            ("In processing", f1(t.processing, 3), "g", "OK" if t.processing_ok else "TRIP"),
            ("In blanket", f1(t.blanket, 4), "g", ""),
            ("Burn rate", f1(t.burn_rate * 1000, 3), "mg/s", ""),
            ("Feed rate", f1(t.feed_rate * 1000, 3), "mg/s", ""),
            ("Breeding rate (TBR {:.2f})".format(b.tbr), f1(t.breed_rate * 1000, 3), "mg/s", ""),
            ("Burned (session)", f1(t.burned, 3), "g", ""),
            ("Bred (session)", f1(t.bred, 3), "g", ""),
        ]
        self.trit.set_rows(rows)
        h = e.health
        for bar, val in zip(self.health, (h.first_wall, h.divertor, h.vessel, h.tf_coils)):
            bar.set_value(val)
        self.dmg.setText(f"disruptions {h.disruptions}  unmitigated {h.unmitigated}  runaway {h.runaways}  "
                         f"FW fluence {h.fluence:.0f} MW s/m2 ({h.dpa():.1e} dpa)")


# =========================================================================== stability
class StabilityPanel(Panel):
    title = "STABILITY"
    command = Signal(str)

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        self.hugill = XYPlot("Density limit space", "1/q95", "n/nGW", xrange=(0, 0.6), yrange=(0, 1.3), hover="nearest")
        self.troyon = XYPlot("Pressure limit space", "li", "betaN", xrange=(0.5, 1.4), yrange=(0, 4.5), hover="nearest")
        plots = QWidget()
        pl = QVBoxLayout(plots)
        pl.setContentsMargins(0, 0, 0, 0)
        pl.addWidget(self.hugill)
        pl.addWidget(self.troyon)
        lay.addWidget(plots, 3)
        right = QVBoxLayout()
        g = QGroupBox("Proximity to operational limits")
        gl = QVBoxLayout(g)
        lim = engine.cfg.machine.beta_n_limit
        self.bars = {
            "fg": MarginBar("Greenwald fraction", "", 0, 1.3, warn=0.95, trip=1.05),
            "bn": MarginBar("betaN / limit", "", 0, 1.2, warn=0.9, trip=1.0),
            "q95": MarginBar("q95", "", 1.5, 6, warn=2.5, trip=2.0, invert=True),
            "vs": MarginBar("VS margin", "", -0.1, 0.5, warn=0.05, trip=0.0, invert=True),
            "rad": MarginBar("Prad / Pheat", "", 0, 1.3, warn=0.8, trip=1.0),
            "risk": MarginBar("Disruption predictor", "", 0, 1, warn=0.6, trip=engine.pcs.dms_threshold),
        }
        self._lim = lim
        for b in self.bars.values():
            gl.addWidget(b)
        right.addWidget(g)
        self.mhd = KVTable(state_col=True)
        g2 = QGroupBox("MHD status")
        QVBoxLayout(g2).addWidget(self.mhd)
        right.addWidget(g2, 1)
        g3 = QGroupBox("Disruption mitigation system")
        dl = QHBoxLayout(g3)
        self.dms_state = StateLabel()
        fire = QPushButton("FIRE DMS  [F8]")
        fire.setProperty("role", "danger")
        fire.clicked.connect(lambda: self.command.emit("dms_fire"))
        dl.addWidget(self.dms_state)
        dl.addWidget(fire)
        right.addWidget(g3)
        rw = QWidget()
        rw.setLayout(right)
        rw.setMinimumWidth(430)
        lay.addWidget(rw, 2)
        mk = self._mk
        self._mini = [mk("Disruption predictor", "-", [("risk", "risk", 0)], ymin=0, ymax=1,
                         limits=[(engine.pcs.dms_threshold, "DMS threshold")]),
                      mk("NTM island width", "m", [("ntm_w", "w", 0)], ymin=0)]
        for c in self._mini:
            c.setMinimumHeight(110)
            right.addWidget(c)

    def refresh(self):
        self.refresh_charts()
        e, v = self.eng, self.eng.v
        t0 = e.t - 600.0
        tq, q95 = e.trend.get("q95", t0)
        _, fg = e.trend.get("fg", t0)
        _, li = e.trend.get("li", t0)
        _, bn = e.trend.get("beta_n", t0)
        ok = q95 > 0.5
        inv_q = np.where(ok, 1.0 / np.maximum(q95, 0.5), np.nan)
        fgv = np.where(ok, fg, np.nan)
        cur = [dict(label="trajectory (10 min)", x=inv_q, y=fgv, kind=0, fade=True, t=tq),
               dict(label="present", x=inv_q[-1:] if len(inv_q) else [], y=fgv[-1:] if len(fgv) else [], kind=0,
                    point=True, point_only=True, legend=False, t=tq[-1:])]
        self.hugill.set_data(cur + [
            dict(label="Greenwald limit", x=np.array([0, 0.6]), y=np.array([1, 1]), kind=LIMIT, text="n = nGW", text_at=-1),
            dict(label="q95 = 2", x=np.array([0.5, 0.5]), y=np.array([0.05, 1.3]), kind=LIMIT, text="q95 = 2", text_at=0),
        ])
        lv = np.where(ok, li, np.nan)
        bv = np.where(ok, bn, np.nan)
        lim = e.cfg.machine.beta_n_limit
        self.troyon.set_data([
            dict(label="trajectory (10 min)", x=lv, y=bv, kind=0, fade=True, t=tq),
            dict(label="present", x=lv[-1:] if len(lv) else [], y=bv[-1:] if len(bv) else [], kind=0,
                 point=True, point_only=True, legend=False, t=tq[-1:]),
            dict(label="no-wall limit 4 li", x=np.array([0.5, 1.4]), y=np.array([2.0, 5.6]), kind=LIMIT,
                 text="betaN = 4 li", text_at=0 if lim > 3.9 else -1),
            dict(label="machine limit", x=np.array([0.5, 1.4]), y=np.array([lim, lim]), kind=LIMIT,
                 text=f"betaN = {lim:.1f}", text_at=-1),
        ])
        alive = v.get("plasma", False)
        self.bars["fg"].set_value(v.get("fg", 0) if alive else None)
        self.bars["bn"].set_value(v.get("beta_n", 0) / max(lim, 1e-3) if alive else None)
        self.bars["q95"].set_value(v.get("q95", 0) if alive else None)
        self.bars["vs"].set_value(v.get("vs_margin", 0) if alive else None)
        self.bars["rad"].set_value(v.get("p_rad", 0) / max(v.get("p_heat", 0), 1e-3) if alive else None)
        self.bars["risk"].trip = e.pcs.dms_threshold
        self.bars["risk"].set_value(v.get("risk", 0) if alive else None)
        ntm = v.get("ntm", "-")
        rows = [
            ("Confinement mode", str(v.get("mode", "-")), "", ""),
            ("ELM frequency", f1(v.get("elm_freq", 0), 2), "Hz", ""),
            ("Last ELM energy loss", f1(v.get("elm_dw", 0), 2), "MJ", ""),
            ("ELM count (pulse)", str(int(v.get("elm_count", 0))), "", ""),
            ("Pedestal alpha / alpha_crit", f"{v.get('alpha_ped', 0):.2f} / {v.get('alpha_crit', 0):.2f}", "", ""),
            ("Sawtooth period", f1(v.get("saw_period", 0), 2), "s", ""),
            ("Sawtooth crashes", str(int(v.get("saw_count", 0))), "", ""),
            ("q = 1 radius", f1(v.get("rho_q1", 0), 3), "rho", ""),
            ("Tearing mode", ntm, "", "WARN" if ntm != "-" else "OK"),
            ("Island width", f1(v.get("ntm_w", 0) * 100, 2), "cm", ""),
            ("Mode locked", "YES" if v.get("locked") else "no", "", "TRIP" if v.get("locked") else "OK"),
        ]
        self.mhd.set_rows(rows)
        pcs = e.pcs
        if pcs.dms_fired:
            self.dms_state.set_state("FIRED", "TRIP")
        elif pcs.dms_armed:
            self.dms_state.set_state("ARMED (AUTO)" if pcs.dms_auto else "ARMED (MANUAL)", "OK")
        else:
            self.dms_state.set_state("DISARMED", "WARN")


# =========================================================================== diagnostics
class DiagnosticsPanel(Panel):
    title = "DIAGNOSTICS"

    UNITS = {
        "ip": "MA", "nbar": "1e20/m3", "te0": "keV", "ti0": "keV", "w_th": "MJ", "p_fus": "MW", "p_rad": "MW",
        "v_loop": "V", "q95": "-", "beta_n": "-", "zeff": "-", "f_t": "-", "q_div": "MW/m2", "t_surf": "C",
    }
    NAMES = {
        "ip": "Rogowski coil plasma current", "nbar": "Interferometer line density", "te0": "ECE central Te",
        "ti0": "CXRS central Ti", "w_th": "Diamagnetic loop W", "p_fus": "Neutron flux monitor Pfus",
        "p_rad": "Bolometer total Prad", "v_loop": "Flux loop voltage", "q95": "Magnetics q95",
        "beta_n": "Magnetics betaN", "zeff": "Visible bremsstrahlung Zeff", "f_t": "NPA tritium fraction",
        "q_div": "IR thermography peak q", "t_surf": "IR thermography T_surf",
    }

    def __init__(self, engine, parent=None):
        super().__init__(engine, parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(2, 2, 2, 2)
        self.meas = QTableWidget(0, 5)
        self.meas.setHorizontalHeaderLabels(["Diagnostic", "Measured", "Model", "Deviation", "Unit"])
        self.meas.verticalHeader().setVisible(False)
        self.meas.verticalHeader().setDefaultSectionSize(18)
        self.meas.setFont(theme.mono_font(8.5))
        self.meas.setEditTriggers(QAbstractItemView.NoEditTriggers)
        self.meas.setAlternatingRowColors(True)
        self.meas.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeToContents)
        self.meas.horizontalHeader().setSectionResizeMode(0, QHeaderView.Stretch)
        g1 = QGroupBox("Plant diagnostics (measured vs. model truth)")
        QVBoxLayout(g1).addWidget(self.meas)
        self.raw = KVTable(headers=("Channel", "Value", ""))
        g2 = QGroupBox("All process variables")
        QVBoxLayout(g2).addWidget(self.raw)
        lay.addWidget(g1, 1)
        lay.addWidget(g2, 1)

    def refresh(self):
        e = self.eng
        m, v = e.meas, e.v
        keys = [k for k in self.NAMES if k in m]
        self.meas.setRowCount(len(keys))
        for i, k in enumerate(keys):
            truth = v.get(k, 0.0)
            meas = m[k]
            dev = (meas - truth) / truth * 100 if isinstance(truth, (int, float)) and abs(truth) > 1e-9 else 0.0
            vals = (self.NAMES[k], fmt_val(meas), fmt_val(truth), f"{dev:+.1f} %", self.UNITS.get(k, ""))
            for c, txt in enumerate(vals):
                it = self.meas.item(i, c)
                if it is None:
                    it = QTableWidgetItem(txt)
                    it.setTextAlignment((Qt.AlignLeft if c in (0, 4) else Qt.AlignRight) | Qt.AlignVCenter)
                    self.meas.setItem(i, c, it)
                elif it.text() != txt:
                    it.setText(txt)
        rows = []
        for k in sorted(v):
            val = v[k]
            if isinstance(val, bool):
                s = "TRUE" if val else "FALSE"
            elif isinstance(val, (int, float)):
                s = fmt_val(float(val))
            elif isinstance(val, dict):
                continue
            else:
                s = str(val)
            rows.append((k, s, ""))
        self.raw.set_rows(rows)
