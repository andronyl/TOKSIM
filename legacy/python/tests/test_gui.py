import os

import pytest

pytest.importorskip("PySide6.QtWidgets")
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
os.environ.setdefault("TOKSIM_AUDIO", "beep")


def test_console_builds_and_refreshes(tmp_path, monkeypatch):
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path))
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    from PySide6.QtWidgets import QApplication, QMessageBox

    from toksim.config import resolve
    from toksim.engine import Engine
    from toksim.ui import theme
    from toksim.ui.mainwindow import MainWindow

    app = QApplication.instance() or QApplication([])
    app.setPalette(theme.palette(theme.DARK))
    eng = Engine(resolve("compact-hts"), seed=3, archive=False)
    eng.cmd_tf_energise()
    eng.advance(31.0)
    eng.cmd_start_pulse()
    eng.advance(12.0)
    w = MainWindow(eng)
    w.running = False
    w.resize(1400, 900)
    w.show()
    for i in range(w.tabs.count()):
        w.tabs.setCurrentIndex(i)
        w._ui_tick()
        app.processEvents()
        assert not w.grab().isNull()
    w.apply_theme(theme.LIGHT)
    w._ui_tick()
    # quitting during a pulse asks for confirmation
    monkeypatch.setattr(QMessageBox, "question", staticmethod(lambda *a, **k: QMessageBox.Yes))
    assert w.close()
