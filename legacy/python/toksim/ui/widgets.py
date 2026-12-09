"""Small reusable console widgets."""
from __future__ import annotations

from PySide6.QtCore import Qt
from PySide6.QtGui import QBrush, QColor
from PySide6.QtWidgets import (QAbstractItemView, QFrame, QHeaderView, QLabel, QTableWidget,
                               QTableWidgetItem)

from . import theme

STATE_COLOURS = {
    "OK": None,
    "NORMAL": None,
    "WARN": theme.WARNING,
    "SERIOUS": theme.SERIOUS,
    "TRIP": theme.CRITICAL,
    "ALARM": theme.CRITICAL,
    "HIGH": theme.CRITICAL,
    "MED": theme.SERIOUS,
    "LOW": theme.WARNING,
}


def state_item(text):
    it = QTableWidgetItem(text)
    it.setTextAlignment(Qt.AlignCenter)
    col = STATE_COLOURS.get(text)
    if col:
        it.setBackground(QBrush(QColor(col)))
        it.setForeground(QBrush(QColor("#0b0b0b" if col in (theme.WARNING, theme.SERIOUS) else "#ffffff")))
    return it


class KVTable(QTableWidget):
    """Parameter / value / unit table with an optional state column.

    rows are (label, value_text, unit[, state]) tuples; set_rows() updates in place
    so selection and scroll position survive refreshes."""

    def __init__(self, headers=("Parameter", "Value", "Unit"), state_col=False, parent=None):
        cols = list(headers) + (["State"] if state_col else [])
        super().__init__(0, len(cols), parent)
        self.state_col = state_col
        self.setHorizontalHeaderLabels(cols)
        self.verticalHeader().setVisible(False)
        self.verticalHeader().setDefaultSectionSize(18)
        self.setEditTriggers(QAbstractItemView.NoEditTriggers)
        self.setSelectionBehavior(QAbstractItemView.SelectRows)
        self.setAlternatingRowColors(True)
        self.setShowGrid(False)
        self.setFont(theme.mono_font(8.5))
        self.setWordWrap(False)
        hh = self.horizontalHeader()
        hh.setSectionResizeMode(0, QHeaderView.Stretch)
        for i in range(1, len(cols)):
            hh.setSectionResizeMode(i, QHeaderView.ResizeToContents)
        hh.setHighlightSections(False)
        self._sig = None

    def set_rows(self, rows):
        if self.rowCount() != len(rows):
            self.setRowCount(len(rows))
        for i, row in enumerate(rows):
            label, val, unit = row[0], row[1], row[2]
            st = row[3] if len(row) > 3 else ""
            self._set(i, 0, label, Qt.AlignLeft | Qt.AlignVCenter)
            self._set(i, 1, val, Qt.AlignRight | Qt.AlignVCenter)
            self._set(i, 2, unit, Qt.AlignLeft | Qt.AlignVCenter)
            if self.state_col:
                cur = self.item(i, 3)
                if cur is None or cur.text() != st:
                    self.setItem(i, 3, state_item(st))

    def _set(self, r, c, text, align):
        it = self.item(r, c)
        if it is None:
            it = QTableWidgetItem(text)
            it.setTextAlignment(align)
            if c == 0 and text.startswith("  ") is False and text.isupper() and len(text) > 2:
                f = it.font()
                f.setBold(True)
                it.setFont(f)
            self.setItem(r, c, it)
        elif it.text() != text:
            it.setText(text)


class StateLabel(QLabel):
    """Text indicator.  The state is always written out; colour is redundant."""

    def __init__(self, text="", parent=None, min_width=110):
        super().__init__(text, parent)
        self.setAlignment(Qt.AlignCenter)
        self.setMinimumWidth(min_width)
        self.setFrameShape(QFrame.Box)
        self.setFont(theme.mono_font(8.5))
        self._key = None

    def set_state(self, text, level="OK"):
        key = (text, level)
        if key == self._key:
            return
        self._key = key
        self.setText(text)
        th = theme.current()
        col = STATE_COLOURS.get(level)
        if col:
            fg = "#0b0b0b" if col in (theme.WARNING, theme.SERIOUS) else "#ffffff"
            self.setStyleSheet(f"QLabel {{ background: {col}; color: {fg}; border: 1px solid {col}; padding: 1px 6px; }}")
        else:
            self.setStyleSheet(f"QLabel {{ background: {th.surface}; color: {th.ink}; border: 1px solid {th.border}; padding: 1px 6px; }}")


def hline():
    f = QFrame()
    f.setFrameShape(QFrame.HLine)
    f.setFrameShadow(QFrame.Plain)
    return f


def f1(v, nd=1):
    try:
        return f"{v:.{nd}f}"
    except (TypeError, ValueError):
        return str(v)
