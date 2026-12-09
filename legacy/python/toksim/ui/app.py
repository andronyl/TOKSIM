"""GUI entry point."""
from __future__ import annotations

import sys

from PySide6.QtCore import QSettings, Qt
from PySide6.QtWidgets import QApplication, QMessageBox

from ..config import ConfigError, builtin_scenarios, resolve
from ..engine import Engine
from . import theme


def main(scenario=None, argv=None) -> int:
    QApplication.setHighDpiScaleFactorRoundingPolicy(Qt.HighDpiScaleFactorRoundingPolicy.PassThrough)
    app = QApplication.instance() or QApplication(argv if argv is not None else sys.argv[:1])
    app.setApplicationName("toksim")
    app.setOrganizationName("toksim")
    app.setDesktopFileName("toksim")
    app.setStyle("Fusion")
    settings = QSettings("toksim", "toksim")
    th = theme.LIGHT if settings.value("view/theme", "dark") == "light" else theme.DARK
    theme.set_current(th)
    app.setPalette(theme.palette(th))
    app.setStyleSheet(theme.stylesheet(th))
    app.setFont(theme.ui_font(9))

    name = scenario or settings.value("session/scenario", None) or "large-sc-tokamak"
    try:
        cfg = resolve(name)
    except ConfigError as exc:
        if scenario:
            QMessageBox.critical(None, "TOKSIM", str(exc))
            return 2
        cfg = resolve(next(iter(builtin_scenarios())))

    from .mainwindow import MainWindow
    eng = Engine(cfg)
    win = MainWindow(eng)
    win.show()
    rc = app.exec()
    settings.setValue("session/scenario", str(win.eng.cfg.source) if win.eng.cfg.source else name)
    return rc
