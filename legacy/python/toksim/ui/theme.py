"""Colours, fonts and the application style sheet.

Series colours follow a fixed categorical order validated for colour-vision
deficiency; status colours (normal / warning / serious / critical) are reserved
for alarm and interlock state and are never used for data series."""
from __future__ import annotations

from dataclasses import dataclass

from PySide6.QtGui import QColor, QFont, QFontDatabase, QPalette


@dataclass(frozen=True)
class Theme:
    name: str
    window: str
    surface: str          # chart / panel surface
    plane: str            # page plane behind panels
    raised: str           # headers, toolbars
    ink: str              # primary text
    ink2: str             # secondary text
    grid: str
    axis: str
    border: str
    select: str
    series: tuple
    seq: tuple            # sequential ramp, low -> high magnitude (perceptually ordered)


# status palette (fixed, never themed)
GOOD = "#0aac23"
WARNING = "#fbb315"
SERIOUS = "#f18a59"
CRITICAL = "#dc3c3d"

_BLUE_RAMP = ("#cce3fd", "#b6d5f8", "#9dc8f7", "#84b9f3", "#6aabf1", "#519ced", "#338ced",
              "#257de0", "#2370cd", "#1b64be", "#1757ac", "#0f4a96", "#0e3d7e")

DARK = Theme(
    name="dark", window="#121212", surface="#191919", plane="#0b0b0b", raised="#222222",
    ink="#efefef", ink2="#9c9c9c", grid="#303030", axis="#474747", border="#333333", select="#2a3d55",
    series=("#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263"),
    # on the dark surface, low magnitude recedes toward the surface (dark steps)
    seq=tuple(reversed(_BLUE_RAMP)),
)

LIGHT = Theme(
    name="light", window="#eeeeee", surface="#ffffff", plane="#f9f9f9", raised="#e4e4e4",
    ink="#191919", ink2="#666666", grid="#e7e7e7", axis="#c2c2c2", border="#c8c8c8", select="#cfe2f8",
    series=("#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"),
    seq=_BLUE_RAMP,
)

_current = DARK


def current() -> Theme:
    return _current


def set_current(th: Theme):
    global _current
    _current = th


def series(i: int) -> QColor:
    return QColor(_current.series[i % len(_current.series)])


def mono_font(pt=9) -> QFont:
    f = QFontDatabase.systemFont(QFontDatabase.FixedFont)
    f.setPointSizeF(pt)
    f.setStyleHint(QFont.Monospace)
    return f


def ui_font(pt=9) -> QFont:
    f = QFontDatabase.systemFont(QFontDatabase.GeneralFont)
    f.setPointSizeF(pt)
    return f


def palette(th: Theme) -> QPalette:
    p = QPalette()
    c = QColor
    p.setColor(QPalette.Window, c(th.window))
    p.setColor(QPalette.WindowText, c(th.ink))
    p.setColor(QPalette.Base, c(th.surface))
    p.setColor(QPalette.AlternateBase, c(th.plane if th.name == "light" else "#1e1e1e"))
    p.setColor(QPalette.ToolTipBase, c(th.raised))
    p.setColor(QPalette.ToolTipText, c(th.ink))
    p.setColor(QPalette.Text, c(th.ink))
    p.setColor(QPalette.Button, c(th.raised))
    p.setColor(QPalette.ButtonText, c(th.ink))
    p.setColor(QPalette.BrightText, c(CRITICAL))
    p.setColor(QPalette.Highlight, c(th.select))
    p.setColor(QPalette.HighlightedText, c(th.ink))
    p.setColor(QPalette.PlaceholderText, c(th.ink2))
    p.setColor(QPalette.Mid, c(th.border))
    p.setColor(QPalette.Dark, c(th.axis))
    for role in (QPalette.WindowText, QPalette.Text, QPalette.ButtonText):
        p.setColor(QPalette.Disabled, role, c(th.ink2))
    return p


def stylesheet(th: Theme) -> str:
    return f"""
QMainWindow, QDialog {{ background: {th.window}; }}
QToolBar {{ background: {th.raised}; border: none; border-bottom: 1px solid {th.border}; spacing: 4px; padding: 2px; }}
QStatusBar {{ background: {th.raised}; border-top: 1px solid {th.border}; }}
QStatusBar QLabel {{ padding: 0 6px; }}
QTabWidget::pane {{ border: 1px solid {th.border}; top: -1px; background: {th.window}; }}
QTabBar::tab {{ background: {th.raised}; color: {th.ink2}; border: 1px solid {th.border}; border-bottom: none;
               padding: 3px 10px; margin-right: 1px; }}
QTabBar::tab:selected {{ background: {th.window}; color: {th.ink}; }}
QGroupBox {{ border: 1px solid {th.border}; margin-top: 14px; padding: 4px 4px 4px 4px; }}
QGroupBox::title {{ subcontrol-origin: margin; left: 6px; padding: 0 3px; color: {th.ink2}; }}
QHeaderView::section {{ background: {th.raised}; color: {th.ink2}; border: none; border-right: 1px solid {th.border};
                        border-bottom: 1px solid {th.border}; padding: 2px 4px; }}
QTableView, QTreeView, QListView, QPlainTextEdit {{ gridline-color: {th.grid}; border: 1px solid {th.border};
                        selection-background-color: {th.select}; selection-color: {th.ink}; }}
QDockWidget::title {{ background: {th.raised}; padding: 3px 6px; border-bottom: 1px solid {th.border}; }}
QPushButton {{ background: {th.raised}; border: 1px solid {th.border}; padding: 3px 10px; min-height: 18px; }}
QPushButton:hover {{ border-color: {th.axis}; }}
QPushButton:pressed {{ background: {th.select}; }}
QPushButton:checked {{ background: {th.select}; border-color: {th.axis}; }}
QPushButton:disabled {{ color: {th.ink2}; }}
QPushButton[role="danger"] {{ border: 1px solid {CRITICAL}; }}
QLineEdit, QSpinBox, QDoubleSpinBox, QComboBox {{ background: {th.surface}; border: 1px solid {th.border};
                        padding: 1px 3px; min-height: 18px; }}
QSplitter::handle {{ background: {th.border}; }}
QToolTip {{ background: {th.raised}; color: {th.ink}; border: 1px solid {th.border}; }}
QMenu {{ background: {th.raised}; border: 1px solid {th.border}; }}
QMenu::item:selected {{ background: {th.select}; }}
QMenuBar {{ background: {th.raised}; }}
QMenuBar::item:selected {{ background: {th.select}; }}
QProgressBar {{ border: 1px solid {th.border}; background: {th.surface}; text-align: center; max-height: 14px; }}
QProgressBar::chunk {{ background: {th.series[0]}; }}
"""
