"""TOKSIM operator console main window."""
from __future__ import annotations

import time
from pathlib import Path

from PySide6.QtCore import QSettings, Qt, QTimer, QUrl
from PySide6.QtGui import QAction, QActionGroup, QDesktopServices, QKeySequence
from PySide6.QtWidgets import (QAbstractItemView, QApplication, QComboBox, QDialog, QDockWidget, QFileDialog,
                               QHBoxLayout, QHeaderView, QLabel, QMainWindow, QMessageBox, QPlainTextEdit,
                               QPushButton, QSplitter, QTableWidget, QTableWidgetItem, QTabWidget, QTextBrowser,
                               QToolBar, QVBoxLayout, QWidget)

from .. import __version__
from ..config import ConfigError, builtin_scenarios, load
from ..engine import FAULTS, PULSE_PHASES, Engine, data_dir
from . import panels as P
from . import theme
from .docs import ABOUT, MODEL_REFERENCE, OPERATOR_GUIDE
from .sound import Annunciator
from .widgets import KVTable, StateLabel, f1, state_item

SPEEDS = [("0.25x", 0.25), ("0.5x", 0.5), ("1x (real time)", 1.0), ("2x", 2.0), ("5x", 5.0), ("10x", 10.0),
          ("20x", 20.0), ("50x", 50.0), ("MAX", 0.0)]
WINDOWS = [("1 min", 60.0), ("2 min", 120.0), ("5 min", 300.0), ("10 min", 600.0), ("30 min", 1800.0),
           ("1 h", 3600.0), ("Entire record", None)]
SEV_ORDER = {"INFO": 0, "WARN": 1, "ALARM": 2}


class MainWindow(QMainWindow):
    def __init__(self, engine: Engine, parent=None):
        super().__init__(parent)
        self.eng = engine
        self.settings = QSettings("toksim", "toksim")
        self.running = True
        self.speed = 1.0
        self._wall_last = time.perf_counter()
        self._rtf = 0.0
        self._rtf_acc = [0.0, 0.0]
        self._log_serial = -1
        self._log_shown = 0
        self._alarm_serial = -1
        self._pulses_shown = -1
        self.annunciator = Annunciator(beep_fallback=QApplication.beep)
        self.annunciator.enabled = self.settings.value("sound/enabled", True, type=bool)
        self.annunciator.set_volume(self.settings.value("sound/volume", 0.8, type=float))

        self.setWindowTitle(f"TOKSIM {__version__} - {engine.cfg.machine.name}")
        self._build_panels()
        self._build_docks()
        self._build_actions()
        self._build_toolbar()
        self._build_status()
        w = self.settings.value("view/window", 120.0, type=float)
        self.set_window(None if w < 0 else w)

        self.sim_timer = QTimer(self)
        self.sim_timer.setTimerType(Qt.PreciseTimer)
        self.sim_timer.timeout.connect(self._sim_tick)
        self.sim_timer.start(20)
        self.ui_timer = QTimer(self)
        self.ui_timer.timeout.connect(self._ui_tick)
        self.ui_timer.start(100)
        geo = self.settings.value("window/geometry")
        if geo is not None:
            self.restoreGeometry(geo)
        else:
            self.resize(1600, 980)
        st = self.settings.value("window/state")
        if st is not None:
            self.restoreState(st)

    # ================================================================== layout
    def _build_panels(self):
        e = self.eng
        self.panels = [P.OverviewPanel(e), P.ProfilesPanel(e), P.EquilibriumPanel(e), P.PCSPanel(e),
                       P.HeatingPanel(e), P.FuellingPanel(e), P.MagnetsPanel(e), P.PlantPanel(e),
                       P.StabilityPanel(e), P.DiagnosticsPanel(e)]
        self.tabs = QTabWidget()
        self.tabs.setDocumentMode(False)
        for p in self.panels:
            self.tabs.addTab(p, p.title.replace("&", "&&"))
            if hasattr(p, "command"):
                p.command.connect(self._panel_command)
        self.tabs.currentChanged.connect(lambda _i: self._refresh_visible())
        self.keytable = KVTable(state_col=True)
        self.keytable.setMinimumWidth(330)
        right = QWidget()
        rl = QVBoxLayout(right)
        rl.setContentsMargins(0, 0, 0, 0)
        hdr = QLabel("KEY PARAMETERS")
        hdr.setFont(theme.ui_font(8))
        rl.addWidget(hdr)
        rl.addWidget(self.keytable)
        sp = QSplitter(Qt.Horizontal)
        sp.addWidget(self.tabs)
        sp.addWidget(right)
        sp.setStretchFactor(0, 4)
        sp.setStretchFactor(1, 1)
        sp.setSizes([1250, 340])
        self.setCentralWidget(sp)

    def _build_docks(self):
        # alarm summary
        aw = QWidget()
        al = QVBoxLayout(aw)
        al.setContentsMargins(2, 2, 2, 2)
        self.alarm_table = QTableWidget(0, 6)
        self.alarm_table.setHorizontalHeaderLabels(["Priority", "Tag", "Group", "Description", "State", "Raised [s]"])
        self.alarm_table.verticalHeader().setVisible(False)
        self.alarm_table.verticalHeader().setDefaultSectionSize(18)
        self.alarm_table.setEditTriggers(QAbstractItemView.NoEditTriggers)
        self.alarm_table.setSelectionBehavior(QAbstractItemView.SelectRows)
        self.alarm_table.setFont(theme.mono_font(8.5))
        hh = self.alarm_table.horizontalHeader()
        hh.setSectionResizeMode(QHeaderView.ResizeToContents)
        hh.setSectionResizeMode(3, QHeaderView.Stretch)
        row = QHBoxLayout()
        for text, fn in (("ACK", self._ack_selected), ("ACK ALL", self._ack_all), ("SHELVE", lambda: self._shelve(True)),
                         ("UNSHELVE", lambda: self._shelve(False)), ("SILENCE HORN", self._silence)):
            b = QPushButton(text)
            b.clicked.connect(fn)
            row.addWidget(b)
        row.addStretch(1)
        self.horn_label = QLabel()
        self.horn_label.setFont(theme.mono_font(8))
        row.addWidget(self.horn_label)
        al.addLayout(row)
        al.addWidget(self.alarm_table)
        # event log
        lw = QWidget()
        ll = QVBoxLayout(lw)
        ll.setContentsMargins(2, 2, 2, 2)
        lrow = QHBoxLayout()
        lrow.addWidget(QLabel("Minimum severity"))
        self.log_filter = QComboBox()
        self.log_filter.addItems(["INFO", "WARN", "ALARM"])
        self.log_filter.currentTextChanged.connect(self._rebuild_log)
        lrow.addWidget(self.log_filter)
        lrow.addStretch(1)
        bexp = QPushButton("Save log...")
        bexp.clicked.connect(self._save_log)
        lrow.addWidget(bexp)
        ll.addLayout(lrow)
        self.log_view = QPlainTextEdit()
        self.log_view.setReadOnly(True)
        self.log_view.setMaximumBlockCount(5000)
        self.log_view.setFont(theme.mono_font(8.5))
        self.log_view.setLineWrapMode(QPlainTextEdit.NoWrap)
        ll.addWidget(self.log_view)
        # pulse archive
        pw = QWidget()
        pl = QVBoxLayout(pw)
        pl.setContentsMargins(2, 2, 2, 2)
        prow = QHBoxLayout()
        b1 = QPushButton("Open archive folder")
        b1.clicked.connect(self._open_archive)
        b2 = QPushButton("Export trend CSV...")
        b2.clicked.connect(self._export_csv)
        prow.addWidget(b1)
        prow.addWidget(b2)
        prow.addStretch(1)
        pl.addLayout(prow)
        self.pulse_table = QTableWidget(0, 12)
        self.pulse_table.setHorizontalHeaderLabels(["Pulse", "Start [s]", "Duration [s]", "Flat-top [s]", "Ip max [MA]",
                                                    "Pfus max [MW]", "Q (1 s avg)", "W max [MJ]", "Efus [GJ]", "ELMs",
                                                    "H-mode [s]", "Termination"])
        self.pulse_table.verticalHeader().setVisible(False)
        self.pulse_table.verticalHeader().setDefaultSectionSize(18)
        self.pulse_table.setEditTriggers(QAbstractItemView.NoEditTriggers)
        self.pulse_table.setFont(theme.mono_font(8.5))
        ph = self.pulse_table.horizontalHeader()
        ph.setSectionResizeMode(QHeaderView.ResizeToContents)
        ph.setSectionResizeMode(11, QHeaderView.Stretch)
        pl.addWidget(self.pulse_table)

        self.bottom_tabs = QTabWidget()
        self.bottom_tabs.addTab(aw, "ALARMS")
        self.bottom_tabs.addTab(lw, "EVENT LOG")
        self.bottom_tabs.addTab(pw, "PULSE ARCHIVE")
        dock = QDockWidget("Alarms / Events / Archive", self)
        dock.setObjectName("bottom_dock")
        dock.setWidget(self.bottom_tabs)
        dock.setFeatures(QDockWidget.DockWidgetMovable | QDockWidget.DockWidgetFloatable)
        self.addDockWidget(Qt.BottomDockWidgetArea, dock)
        self.resizeDocks([dock], [230], Qt.Vertical)
        self.bottom_dock = dock

    def _act(self, text, slot, shortcut=None, checkable=False, tip=None):
        a = QAction(text, self)
        if shortcut:
            a.setShortcut(QKeySequence(shortcut))
            a.setShortcutContext(Qt.ApplicationShortcut)
        a.setCheckable(checkable)
        if tip:
            a.setStatusTip(tip)
        a.triggered.connect(slot)
        return a

    def _build_actions(self):
        mb = self.menuBar()
        # File
        m = mb.addMenu("&File")
        sc = m.addMenu("Load built-in scenario")
        for name, path in builtin_scenarios().items():
            sc.addAction(self._act(name, lambda _=False, p=path: self._load_scenario(p)))
        m.addAction(self._act("Open scenario file...", self._open_scenario, "Ctrl+O"))
        m.addSeparator()
        m.addAction(self._act("Save plant snapshot...", self._save_snapshot, "Ctrl+S"))
        m.addAction(self._act("Restore plant snapshot...", self._load_snapshot, "Ctrl+R"))
        m.addSeparator()
        m.addAction(self._act("Export trend CSV...", self._export_csv, "Ctrl+E"))
        m.addAction(self._act("Open pulse archive folder", self._open_archive))
        m.addSeparator()
        m.addAction(self._act("Quit", self.close, "Ctrl+Q"))
        # Simulation
        m = mb.addMenu("&Simulation")
        self.a_run = self._act("Run", self._toggle_run, "Space", checkable=True)
        self.a_run.setChecked(True)
        m.addAction(self.a_run)
        m.addAction(self._act("Single step (10 ms)", self._single_step, "Ctrl+Right"))
        m.addAction(self._act("Advance 1 s", lambda: self._advance(1.0), "Ctrl+Shift+Right"))
        sm = m.addMenu("Speed")
        self.speed_group = QActionGroup(self)
        for lab, val in SPEEDS:
            a = self._act(lab, lambda _=False, v=val: self.set_speed(v), checkable=True)
            a.setChecked(val == 1.0)
            self.speed_group.addAction(a)
            sm.addAction(a)
        m.addSeparator()
        fm = m.addMenu("Inject fault (instructor)")
        for key, desc in FAULTS.items():
            fm.addAction(self._act(desc, lambda _=False, k=key: self._command("inject_fault", k)))
        m.addAction(self._act("Clear injected faults", lambda: self._command("clear_faults")))
        m.addSeparator()
        m.addAction(self._act("Maintenance: replace in-vessel components", self._maintenance))
        m.addAction(self._act("Reset plant (cold start)", self._reset_plant))
        # Plant
        m = mb.addMenu("&Plant")
        m.addAction(self._act("Energise TF coils", lambda: self._command("tf_energise")))
        m.addAction(self._act("De-energise TF coils", lambda: self._command("tf_deenergise")))
        m.addSeparator()
        self.a_start = self._act("Start pulse", lambda: self._command("start_pulse"), "F5")
        self.a_soft = self._act("Soft stop (controlled ramp-down)", lambda: self._command("soft_stop"), "F6")
        self.a_fast = self._act("Fast shutdown", lambda: self._command("fast_shutdown"), "F7")
        self.a_dms = self._act("Fire disruption mitigation (DMS)", self._dms_fire, "F8")
        for a in (self.a_start, self.a_soft, self.a_fast, self.a_dms):
            m.addAction(a)
        m.addSeparator()
        self.a_auto = self._act("Automatic pulse cycling", self._toggle_auto, checkable=True)
        m.addAction(self.a_auto)
        # Alarms
        m = mb.addMenu("&Alarms")
        self.a_silence = self._act("Silence horn", self._silence, "F9")
        self.a_ackall = self._act("Acknowledge all", self._ack_all, "Shift+F9")
        m.addAction(self.a_silence)
        m.addAction(self.a_ackall)
        m.addSeparator()
        self.a_sound = self._act("Audible alarms", self._toggle_sound, checkable=True)
        self.a_sound.setChecked(self.annunciator.enabled)
        m.addAction(self.a_sound)
        vm = m.addMenu("Horn volume")
        vg = QActionGroup(self)
        cur = self.annunciator.volume
        for pct in (25, 50, 80, 100):
            a = self._act(f"{pct} %", lambda _=False, v=pct / 100: self._set_volume(v), checkable=True)
            a.setChecked(abs(cur - pct / 100) < 0.01)
            vg.addAction(a)
            vm.addAction(a)
        tm = m.addMenu("Test horn")
        for name in ("HIGH", "MED", "LOW", "DISRUPTION", "TRIP"):
            tm.addAction(self._act(name.title() if name != "MED" else "Medium",
                                   lambda _=False, n=name: self._test_sound(n)))
        # View
        m = mb.addMenu("&View")
        wm = m.addMenu("Trend window")
        self.win_group = QActionGroup(self)
        self._win_actions = {}
        for lab, val in WINDOWS:
            a = self._act(lab, lambda _=False, v=val: self.set_window(v), checkable=True)
            self.win_group.addAction(a)
            wm.addAction(a)
            self._win_actions[val] = a
        thm = m.addMenu("Theme")
        tg = QActionGroup(self)
        for th in (theme.DARK, theme.LIGHT):
            a = self._act(th.name.title(), lambda _=False, t=th: self.apply_theme(t), checkable=True)
            a.setChecked(theme.current() is th)
            tg.addAction(a)
            thm.addAction(a)
        m.addSeparator()
        for i, p in enumerate(self.panels):
            m.addAction(self._act(p.title.title(), lambda _=False, j=i: self.tabs.setCurrentIndex(j), f"Ctrl+{(i + 1) % 10}"))
        m.addSeparator()
        m.addAction(self.bottom_dock.toggleViewAction())
        # Help
        m = mb.addMenu("&Help")
        m.addAction(self._act("Operator guide", lambda: self._doc("Operator guide", OPERATOR_GUIDE), "F1"))
        m.addAction(self._act("Model reference", lambda: self._doc("Model reference", MODEL_REFERENCE)))
        m.addAction(self._act("About TOKSIM", lambda: QMessageBox.about(self, "About TOKSIM", ABOUT.format(version=__version__))))

    def _build_toolbar(self):
        tb = QToolBar("Main")
        tb.setObjectName("main_toolbar")
        tb.setMovable(False)
        self.addToolBar(tb)
        self.b_run = QPushButton("RUNNING")
        self.b_run.setCheckable(True)
        self.b_run.setChecked(True)
        self.b_run.clicked.connect(lambda: self.a_run.trigger())
        tb.addWidget(self.b_run)
        self.speed_box = QComboBox()
        for lab, val in SPEEDS:
            self.speed_box.addItem(lab, val)
        self.speed_box.setCurrentIndex(2)
        self.speed_box.currentIndexChanged.connect(lambda i: self.set_speed(self.speed_box.itemData(i)))
        tb.addWidget(self.speed_box)
        tb.addSeparator()
        for text, cmd in (("TF ON", "tf_energise"), ("START F5", "start_pulse"), ("SOFT STOP F6", "soft_stop"),
                          ("FAST SHUTDOWN F7", "fast_shutdown")):
            b = QPushButton(text)
            b.clicked.connect(lambda _=False, c=cmd: self._command(c))
            if cmd == "fast_shutdown":
                b.setProperty("role", "danger")
            tb.addWidget(b)
        b = QPushButton("DMS F8")
        b.setProperty("role", "danger")
        b.clicked.connect(self._dms_fire)
        tb.addWidget(b)
        tb.addSeparator()
        b = QPushButton("SILENCE F9")
        b.clicked.connect(self._silence)
        tb.addWidget(b)
        b = QPushButton("ACK ALL")
        b.clicked.connect(self._ack_all)
        tb.addWidget(b)
        tb.addSeparator()
        self.l_time = QLabel()
        self.l_time.setFont(theme.mono_font(9))
        tb.addWidget(self.l_time)
        self.l_phase = StateLabel(min_width=190)
        tb.addWidget(self.l_phase)
        self.l_mode = StateLabel(min_width=70)
        tb.addWidget(self.l_mode)
        self.l_alarms = StateLabel(min_width=170)
        tb.addWidget(self.l_alarms)

    def _build_status(self):
        sb = self.statusBar()
        self.s_rtf = QLabel()
        self.s_step = QLabel()
        self.s_scen = QLabel()
        self.s_sound = QLabel()
        for w in (self.s_rtf, self.s_step, self.s_sound, self.s_scen):
            w.setFont(theme.mono_font(8))
            sb.addPermanentWidget(w)

    # ================================================================== simulation loop
    def set_speed(self, v):
        self.speed = v
        idx = [s[1] for s in SPEEDS].index(v) if v in [s[1] for s in SPEEDS] else 2
        if self.speed_box.currentIndex() != idx:
            self.speed_box.blockSignals(True)
            self.speed_box.setCurrentIndex(idx)
            self.speed_box.blockSignals(False)
        for a in self.speed_group.actions():
            a.setChecked(a.text() == SPEEDS[idx][0])

    def _toggle_run(self, on):
        self.running = on
        self.b_run.setChecked(on)
        self.b_run.setText("RUNNING" if on else "PAUSED")
        self._wall_last = time.perf_counter()

    def _single_step(self):
        if self.running:
            self.a_run.trigger()
        self.eng.step()
        self._ui_tick()

    def _advance(self, s):
        if self.running:
            self.a_run.trigger()
        self.eng.advance(s)
        self._ui_tick()

    def _sim_tick(self):
        now = time.perf_counter()
        wall_dt = min(now - self._wall_last, 0.25)
        self._wall_last = now
        if not self.running:
            self._rtf = 0.0
            return
        budget = 0.016
        t0 = time.perf_counter()
        sim0 = self.eng.t
        try:
            if self.speed <= 0:
                while time.perf_counter() - t0 < budget:
                    for _ in range(10):
                        self.eng.step()
            else:
                target = sim0 + self.speed * wall_dt + getattr(self, "_debt", 0.0)
                while self.eng.t < target - 1e-9 and time.perf_counter() - t0 < budget:
                    self.eng.step()
                self._debt = min(max(target - self.eng.t, 0.0), 0.5 * self.speed)
        except Exception as exc:  # pragma: no cover - surfaced to the operator
            self.a_run.trigger()
            QMessageBox.critical(self, "Simulation error", f"The simulation stopped with an internal error:\n\n{exc!r}")
            raise
        self._rtf_acc[0] += self.eng.t - sim0
        self._rtf_acc[1] += wall_dt

    # ================================================================== refresh
    def _refresh_visible(self):
        w = self.tabs.currentWidget()
        if w is not None:
            w.refresh()

    def _ui_tick(self):
        e = self.eng
        v = e.v
        self._refresh_visible()
        self._refresh_keytable()
        # toolbar status
        self.l_time.setText(f" SIM {e.t:10.2f} s   PULSE {e.pulse_no:4d}  {e.cfg.machine.name.split()[0]} ")
        ph = e.phase
        lvl = "TRIP" if ph in ("TERMINATION", "POST-DISRUPTION") else ("WARN" if e._fast else "OK")
        self.l_phase.set_state(ph, lvl)
        mode = v.get("mode", "-")
        self.l_mode.set_state(f"{mode}-MODE" if mode in ("H", "L") else "NO PLASMA" if mode == "-" else str(mode),
                              "TRIP" if mode == "DIS" else "OK")
        n, unack, hi = e.alarms.counts()
        if hi:
            self.l_alarms.set_state(f"ALARMS {n}  UNACK {unack}  HIGH {hi}", "TRIP")
        elif n:
            self.l_alarms.set_state(f"ALARMS {n}  UNACK {unack}", "WARN")
        else:
            self.l_alarms.set_state("NO ACTIVE ALARMS", "OK")
        # alarms, log, archive
        if e.alarms.serial != self._alarm_serial:
            self._alarm_serial = e.alarms.serial
            self._refresh_alarms()
        if e.log.serial != self._log_serial:
            self._append_log()
        if len(e.pulses) != self._pulses_shown:
            self._refresh_pulses()
        # audible annunciation
        self.annunciator.update(e, time.monotonic())
        an = self.annunciator
        sounding = bool(an._known_unacked)
        horn = "MUTED" if not an.enabled else ("SILENCED" if an.silenced and sounding else ("SOUNDING" if sounding else "quiet"))
        self.horn_label.setText(f"horn: {horn}   backend: {an.backend}")
        # status bar
        if self._rtf_acc[1] > 0.5:
            self._rtf = self._rtf_acc[0] / self._rtf_acc[1]
            self._rtf_acc = [0.0, 0.0]
        self.s_rtf.setText(f"speed {self._rtf:6.2f}x real time" if self.running else "PAUSED")
        self.s_step.setText(f"step {e.wall_time_per_step * 1e3:5.2f} ms")
        self.s_sound.setText("audible alarms " + ("ON" if an.enabled else "OFF"))
        self.s_scen.setText(e.cfg.source)

    def _refresh_keytable(self):
        e = self.eng
        v = e.v
        m = e.cfg.machine
        alive = v.get("plasma", False)

        def lim(val, warn, trip, low=False):
            if not alive:
                return ""
            if (val <= trip) if low else (val >= trip):
                return "TRIP"
            if (val <= warn) if low else (val >= warn):
                return "WARN"
            return "OK"

        q_lim = e.cfg.blanket.divertor_q_limit
        rows = [
            ("PLASMA", "", "", ""),
            ("Plasma current", f1(v.get("ip", 0), 3), "MA", ""),
            ("Line-avg density", f1(v.get("nbar", 0), 3), "1e20/m3", ""),
            ("Greenwald fraction", f1(v.get("fg", 0), 3), "-", lim(v.get("fg", 0), 0.95, 1.05)),
            ("Te(0) / Ti(0)", f"{v.get('te0', 0):.1f} / {v.get('ti0', 0):.1f}", "keV", ""),
            ("Stored energy", f1(v.get("w_th", 0), 1), "MJ", ""),
            ("Confinement time", f1(v.get("tau_e", 0), 3), "s", ""),
            ("H98(y,2)", f1(v.get("h98", 0), 2), "-", ""),
            ("Fusion power", f1(v.get("p_fus", 0), 1), "MW", ""),
            ("Q", f1(v.get("q_plasma", 0), 2), "-", ""),
            ("Auxiliary heating", f1(v.get("p_aux", 0), 1), "MW", ""),
            ("Radiated power", f1(v.get("p_rad", 0), 1), "MW", ""),
            ("Psep / P_LH", f"{v.get('p_sep', 0):.1f} / {v.get('p_lh', 0):.1f}", "MW", ""),
            ("beta_N", f1(v.get("beta_n", 0), 2), "-", lim(v.get("beta_n", 0), 0.9 * m.beta_n_limit, m.beta_n_limit)),
            ("q95", f1(v.get("q95", 0), 2), "-", lim(v.get("q95", 9), 2.5, 2.0, low=True)),
            ("li(3)", f1(v.get("li", 0), 3), "-", ""),
            ("Z_eff", f1(v.get("zeff", 0), 2), "-", lim(v.get("zeff", 0), 2.2, 3.0)),
            ("ELM frequency", f1(v.get("elm_freq", 0), 1), "Hz", ""),
            ("Disruption predictor", f1(v.get("risk", 0), 2), "-", lim(v.get("risk", 0), 0.6, e.pcs.dms_threshold)),
            ("EXHAUST", "", "", ""),
            ("Divertor peak q", f1(v.get("q_div", 0), 1), "MW/m2", lim(v.get("q_div", 0), 0.8 * q_lim, q_lim)),
            ("Detachment", v.get("detach", "-"), "", ""),
            ("PLANT", "", "", ""),
            ("Toroidal field", f1(v.get("b0", 0), 2), "T", ""),
            ("CS flux remaining", f1(v.get("cs_frac", 0) * 100, 1), "%", ""),
            ("TF margin", f1(v.get("tf_margin", 0), 2), "K", lim(v.get("tf_margin", 9), 1.0, 0.3, low=True) if v.get("tf_on") else ""),
            ("Thermal power", f1(v.get("p_th", 0), 0), "MWth", ""),
            ("Net electric", f1(v.get("p_net", 0), 1), "MWe", ""),
            ("Tritium storage", f1(v.get("t_storage", 0), 1), "g", ""),
        ]
        if not alive:
            # no plasma: plasma rows show no value rather than the last computed state
            section = None
            for i, r in enumerate(rows):
                if r[1] == "" and r[2] == "":
                    section = r[0]
                elif section in ("PLASMA", "EXHAUST"):
                    rows[i] = (r[0], "---", r[2], "")
        self.keytable.set_rows(rows)

    def _refresh_alarms(self):
        al = self.eng.alarms.sorted()
        t = self.alarm_table
        sel = {t.item(i.row(), 1).text() for i in t.selectionModel().selectedRows() if t.item(i.row(), 1)}
        t.setRowCount(len(al))
        for i, a in enumerate(al):
            pr = {1: "HIGH", 2: "MED", 3: "LOW"}[a.d.priority]
            t.setItem(i, 0, state_item(pr) if a.state == "ACTIVE/UNACK" else QTableWidgetItem(pr))
            for c, txt in enumerate((a.d.tag, a.d.group, a.d.text, a.state, f"{a.t_raised:.2f}"), start=1):
                it = QTableWidgetItem(txt)
                if c == 5:
                    it.setTextAlignment(Qt.AlignRight | Qt.AlignVCenter)
                t.setItem(i, c, it)
            if a.d.tag in sel:
                t.selectRow(i)
        idx = self.bottom_tabs.indexOf(self.bottom_tabs.widget(0))
        n, unack, _ = self.eng.alarms.counts()
        self.bottom_tabs.setTabText(idx, f"ALARMS ({n})" if n else "ALARMS")

    def _append_log(self):
        log = self.eng.log
        new = log.serial - self._log_serial if self._log_serial >= 0 else len(log.entries)
        new = min(new, len(log.entries))
        self._log_serial = log.serial
        minsev = SEV_ORDER[self.log_filter.currentText()]
        lines = [self._fmt_log(e) for e in log.entries[len(log.entries) - new:] if SEV_ORDER.get(e.severity, 0) >= minsev]
        if lines:
            self.log_view.appendPlainText("\n".join(lines))

    @staticmethod
    def _fmt_log(e):
        return f"{e.t:11.2f}  {e.severity:<5s}  {e.source:<11s} {e.text}"

    def _rebuild_log(self):
        self.log_view.clear()
        minsev = SEV_ORDER[self.log_filter.currentText()]
        self.log_view.appendPlainText("\n".join(self._fmt_log(e) for e in self.eng.log.entries
                                                if SEV_ORDER.get(e.severity, 0) >= minsev))
        self._log_serial = self.eng.log.serial

    def _refresh_pulses(self):
        ps = self.eng.pulses
        self._pulses_shown = len(ps)
        t = self.pulse_table
        t.setRowCount(len(ps))
        for i, p in enumerate(reversed(ps)):
            vals = (str(p["pulse"]), f"{p['t_start']:.1f}", f"{p.get('duration', 0):.1f}", f"{p['t_flattop']:.1f}",
                    f"{p['max_ip']:.2f}", f"{p['max_pfus']:.1f}", f"{p['max_q']:.2f}", f"{p['max_w']:.0f}",
                    f"{p['e_fus']:.2f}", str(p["elms"]), f"{p['h_mode_time']:.1f}", p.get("reason", ""))
            for c, txt in enumerate(vals):
                it = QTableWidgetItem(txt)
                if c < 11:
                    it.setTextAlignment(Qt.AlignRight | Qt.AlignVCenter)
                t.setItem(i, c, it)

    # ================================================================== commands
    def _command(self, name, *args):
        ok = self.eng.cmd(name, *args)
        if ok is False:
            last = self.eng.log.entries[-1].text if self.eng.log.entries else "command refused"
            self.statusBar().showMessage(last, 6000)
        self._ui_tick()

    def _panel_command(self, name):
        if name == "dms_fire":
            self._dms_fire()
        else:
            self._command(name)

    def _dms_fire(self):
        if self.eng.plasma is None or not self.eng.plasma.alive:
            self.statusBar().showMessage("DMS: no plasma", 4000)
            return
        r = QMessageBox.warning(self, "Fire DMS",
                                "Fire the disruption mitigation system?\n\nThis terminates the plasma with a "
                                "mitigated disruption.", QMessageBox.Yes | QMessageBox.Cancel, QMessageBox.Cancel)
        if r == QMessageBox.Yes:
            self._command("dms_fire")

    def _toggle_auto(self, on):
        self.eng.auto_cycle = on
        self.eng.log.add(self.eng.t, "INFO", "SEQUENCER", "automatic pulse cycling " + ("ON" if on else "OFF"))

    def _maintenance(self):
        if QMessageBox.question(self, "Maintenance", "Replace first wall and divertor cassettes and condition the wall?") \
                == QMessageBox.Yes:
            self._command("maintenance")

    def _reset_plant(self):
        if self.eng.phase in PULSE_PHASES and QMessageBox.question(
                self, "Reset plant", "A pulse is in progress. Reset the plant to a cold start anyway?") != QMessageBox.Yes:
            return
        self.set_engine(Engine(self.eng.cfg, seed=self.eng.seed + 1))

    # alarms -------------------------------------------------------------
    def _selected_tags(self):
        t = self.alarm_table
        return [t.item(i.row(), 1).text() for i in t.selectionModel().selectedRows() if t.item(i.row(), 1)]

    def _ack_selected(self):
        for tag in self._selected_tags():
            self.eng.alarms.ack(tag)
        self._ui_tick()

    def _ack_all(self):
        self.eng.alarms.ack_all()
        self.annunciator.stop()
        self._ui_tick()

    def _shelve(self, on):
        for tag in self._selected_tags():
            self.eng.alarms.shelve(tag, on)
            self.eng.log.add(self.eng.t, "INFO", "ALARMS", f"[{tag}] {'shelved' if on else 'unshelved'} by operator")
        self._ui_tick()

    def _silence(self):
        self.annunciator.silence()
        self._ui_tick()

    def _toggle_sound(self, on):
        self.annunciator.enabled = on
        if not on:
            self.annunciator.stop()
        self.settings.setValue("sound/enabled", on)

    def _set_volume(self, v):
        self.annunciator.set_volume(v)
        self.settings.setValue("sound/volume", v)

    def _test_sound(self, name):
        was = self.annunciator.enabled
        self.annunciator.enabled = True
        self.annunciator.play(name)
        self.annunciator.enabled = was

    # files --------------------------------------------------------------
    def _load_scenario(self, path):
        try:
            cfg = load(path)
        except (ConfigError, OSError) as exc:
            QMessageBox.critical(self, "Scenario error", str(exc))
            return
        if self.eng.phase in PULSE_PHASES and QMessageBox.question(
                self, "Load scenario", "A pulse is in progress. Discard the plant state and load the new scenario?") \
                != QMessageBox.Yes:
            return
        self.set_engine(Engine(cfg, seed=self.eng.seed))

    def _open_scenario(self):
        path, _ = QFileDialog.getOpenFileName(self, "Open scenario", str(Path.cwd()), "Scenario (*.toml)")
        if path:
            self._load_scenario(path)

    def _save_snapshot(self):
        d = data_dir() / "snapshots"
        d.mkdir(parents=True, exist_ok=True)
        path, _ = QFileDialog.getSaveFileName(self, "Save plant snapshot", str(d / f"snapshot_t{self.eng.t:.0f}.tsim"),
                                              "TOKSIM snapshot (*.tsim)")
        if path:
            try:
                self.eng.save_state(path)
                self.statusBar().showMessage(f"snapshot saved to {path}", 5000)
            except OSError as exc:
                QMessageBox.critical(self, "Save failed", str(exc))

    def _load_snapshot(self):
        d = data_dir() / "snapshots"
        path, _ = QFileDialog.getOpenFileName(self, "Restore plant snapshot", str(d), "TOKSIM snapshot (*.tsim)")
        if not path:
            return
        if QMessageBox.warning(self, "Restore snapshot",
                               "Snapshots are Python pickle files and can execute code when loaded.\n"
                               "Only restore snapshots you created yourself.\n\nContinue?",
                               QMessageBox.Yes | QMessageBox.Cancel) != QMessageBox.Yes:
            return
        try:
            eng = Engine.load_state(path)
        except Exception as exc:
            QMessageBox.critical(self, "Restore failed", f"{exc}")
            return
        self.set_engine(eng)

    def _export_csv(self):
        path, _ = QFileDialog.getSaveFileName(self, "Export trend data", str(Path.cwd() / "toksim_trend.csv"), "CSV (*.csv)")
        if path:
            self.eng.export_csv(path)
            self.statusBar().showMessage(f"trend data written to {path}", 5000)

    def _save_log(self):
        path, _ = QFileDialog.getSaveFileName(self, "Save event log", str(Path.cwd() / "toksim_events.log"), "Log (*.log *.txt)")
        if path:
            with open(path, "w") as fh:
                for e in self.eng.log.entries:
                    fh.write(self._fmt_log(e) + "\n")

    def _open_archive(self):
        d = data_dir() / "pulses"
        d.mkdir(parents=True, exist_ok=True)
        QDesktopServices.openUrl(QUrl.fromLocalFile(str(d)))

    def _doc(self, title, md):
        dlg = QDialog(self)
        dlg.setWindowTitle(title)
        dlg.resize(820, 720)
        lay = QVBoxLayout(dlg)
        tb = QTextBrowser()
        tb.setOpenExternalLinks(True)
        tb.setMarkdown(md)
        lay.addWidget(tb)
        dlg.show()

    # ================================================================== engine swap / view
    def set_engine(self, eng):
        self.eng = eng
        for p in self.panels:
            p.set_engine(eng)
        self.a_auto.setChecked(eng.auto_cycle)
        self._log_serial = -1
        self.log_view.clear()
        self._alarm_serial = -1
        self._pulses_shown = -1
        self.annunciator = Annunciator(beep_fallback=QApplication.beep) if self.annunciator is None else self.annunciator
        self.annunciator._known_unacked = set()
        self.annunciator._log_serial = None
        self.setWindowTitle(f"TOKSIM {__version__} - {eng.cfg.machine.name}")
        self._ui_tick()

    def set_window(self, seconds):
        for p in self.panels:
            p.set_window(seconds)
        a = self._win_actions.get(seconds)
        if a is not None:
            a.setChecked(True)
        self.settings.setValue("view/window", seconds if seconds is not None else -1.0)

    def apply_theme(self, th):
        theme.set_current(th)
        app = QApplication.instance()
        app.setPalette(theme.palette(th))
        app.setStyleSheet(theme.stylesheet(th))
        self.settings.setValue("view/theme", th.name)
        for w in self.findChildren(StateLabel):
            w._key = None
        self._ui_tick()
        self.update()

    def closeEvent(self, ev):
        if self.eng.phase in PULSE_PHASES:
            r = QMessageBox.question(self, "Quit", "A pulse is in progress. Quit anyway?")
            if r != QMessageBox.Yes:
                ev.ignore()
                return
        self.settings.setValue("window/geometry", self.saveGeometry())
        self.settings.setValue("window/state", self.saveState())
        self.annunciator.stop()
        ev.accept()
