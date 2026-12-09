"""Audible alarm annunciation.

Tones are synthesised at start-up (no bundled audio assets) and written as
16-bit WAV files to the user cache directory.  Each alarm priority has its own
pulse pattern, loosely following the burst structure used for medical/industrial
alarm signals (IEC 60601-1-8 style):

  HIGH        10-pulse burst (3 + 2, repeated), 880 Hz with harmonics, repeats every 4 s
  MEDIUM      3-pulse burst, 660 Hz, repeats every 10 s
  LOW         2-pulse soft chime, once per new alarm
  DISRUPTION  rising two-tone klaxon, once per event
  TRIP        short descending double tone for heating / interlock trips

Playback back-ends, in order of preference: QtMultimedia (QSoundEffect), then a
command-line player (pw-play, paplay, aplay), then QApplication.beep().  Set
TOKSIM_AUDIO=cli or TOKSIM_AUDIO=beep to force a fallback.  The annunciator
never blocks the simulation thread.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import wave
from pathlib import Path

import numpy as np

RATE = 48000

try:  # pragma: no cover - depends on the Qt build and system libraries
    from PySide6.QtCore import QUrl
    from PySide6.QtMultimedia import QMediaDevices, QSoundEffect
    _HAVE_QTMM = True
except Exception:  # ImportError, or missing libEGL/libpulse at load time
    _HAVE_QTMM = False


def _cache_dir() -> Path:
    base = os.environ.get("XDG_CACHE_HOME") or os.path.join(os.path.expanduser("~"), ".cache")
    return Path(base) / "toksim" / "sounds"


def _tone(freq, dur, harmonics=(1.0, 0.5, 0.3, 0.2), attack=0.012, release=0.03):
    t = np.arange(int(RATE * dur)) / RATE
    y = np.zeros_like(t)
    for k, amp in enumerate(harmonics, start=1):
        y += amp * np.sin(2 * np.pi * freq * k * t)
    env = np.ones_like(t)
    na, nr = int(attack * RATE), int(release * RATE)
    if na:
        env[:na] = np.linspace(0, 1, na)
    if nr:
        env[-nr:] = np.minimum(env[-nr:], np.linspace(1, 0, nr))
    return y * env / sum(harmonics)


def _silence(dur):
    return np.zeros(int(RATE * dur))


def _sweep(f0, f1, dur):
    t = np.arange(int(RATE * dur)) / RATE
    f = f0 + (f1 - f0) * t / dur
    phase = 2 * np.pi * np.cumsum(f) / RATE
    y = np.sin(phase) + 0.45 * np.sin(2 * phase) + 0.25 * np.sin(3 * phase)
    env = np.minimum(1.0, np.minimum(t / 0.02, (dur - t) / 0.04))
    return y * env / 1.7


def _patterns():
    hi = []
    for group in (3, 2):
        for _ in range(group):
            hi += [_tone(880, 0.14), _silence(0.07)]
        hi.append(_silence(0.25))
    for group in (3, 2):
        for _ in range(group):
            hi += [_tone(880, 0.14), _silence(0.07)]
        hi.append(_silence(0.1))
    med = [_tone(660, 0.2), _silence(0.1), _tone(660, 0.2), _silence(0.1), _tone(523, 0.25)]
    low = [_tone(784, 0.18, harmonics=(1.0, 0.2)), _silence(0.08), _tone(587, 0.3, harmonics=(1.0, 0.2))]
    klax = []
    for _ in range(3):
        klax += [_sweep(520, 1150, 0.45), _silence(0.08)]
    trip = [_tone(988, 0.1), _silence(0.04), _tone(740, 0.16)]
    return {
        "HIGH": (np.concatenate(hi), 0.55),
        "MED": (np.concatenate(med), 0.45),
        "LOW": (np.concatenate(low), 0.35),
        "DISRUPTION": (np.concatenate(klax), 0.6),
        "TRIP": (np.concatenate(trip), 0.4),
    }


def _write_wav(path: Path, y, gain):
    pcm = np.clip(y * gain, -1, 1)
    pcm = (pcm * 32767).astype("<i2")
    pcm = np.repeat(pcm, 2)          # interleaved stereo
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(pcm.tobytes())


class Annunciator:
    """Audible alarm horn driven from the alarm manager and the event log."""

    REPEAT = {"HIGH": 4.0, "MED": 10.0}

    def __init__(self, beep_fallback=None):
        self.enabled = True
        self.volume = 0.8
        self.silenced = False            # operator SILENCE: horn quiet until a new alarm
        self.backend = "none"
        self._beep = beep_fallback
        self._effects = {}
        self._files = {}
        self._player = None
        self._last_play = {}
        self._known_unacked: set[str] = set()
        self._log_serial = None
        self._proc = None
        try:
            d = _cache_dir()
            d.mkdir(parents=True, exist_ok=True)
            for name, (y, gain) in _patterns().items():
                p = d / f"{name.lower()}.wav"
                _write_wav(p, y, gain)
                self._files[name] = p
        except OSError:
            self._files = {}
        if self._files and _HAVE_QTMM and os.environ.get("TOKSIM_AUDIO", "") not in ("cli", "beep"):
            try:
                if not QMediaDevices.audioOutputs():
                    raise RuntimeError("no audio output device")
                for name, p in self._files.items():
                    e = QSoundEffect()
                    e.setSource(QUrl.fromLocalFile(str(p)))
                    e.setVolume(self.volume)
                    self._effects[name] = e
                self.backend = "QtMultimedia"
            except Exception:  # pragma: no cover
                self._effects = {}
                self.backend = "none"
        if not self._effects and self._files and os.environ.get("TOKSIM_AUDIO", "") != "beep":
            for exe in ("pw-play", "paplay", "aplay"):
                path = shutil.which(exe)
                if path:
                    self._player = [path] + (["-q"] if exe == "aplay" else [])
                    self.backend = exe
                    break
        if self.backend == "none" and beep_fallback is not None:
            self.backend = "system beep"

    # ---------------------------------------------------------------- playback
    def set_volume(self, v):
        self.volume = max(0.0, min(1.0, v))
        for e in self._effects.values():
            e.setVolume(self.volume)

    def play(self, name, now=None):
        if not self.enabled or self.volume <= 0:
            return
        if now is not None:
            self._last_play[name] = now
        if name in self._effects:
            self._effects[name].play()
        elif self._player and name in self._files:
            if self._proc is not None and self._proc.poll() is None:
                if name not in ("DISRUPTION", "HIGH"):
                    return
                self._proc.terminate()
            args = list(self._player)
            if self.backend == "pw-play":
                args += ["--volume", f"{self.volume:.2f}"]
            elif self.backend == "paplay":
                args += [f"--volume={int(self.volume * 65536)}"]
            try:
                self._proc = subprocess.Popen(args + [str(self._files[name])], stdout=subprocess.DEVNULL,
                                              stderr=subprocess.DEVNULL)
            except OSError:
                self._player = None
        elif self._beep is not None:
            self._beep()

    def stop(self):
        for e in self._effects.values():
            e.stop()
        if self._proc is not None and self._proc.poll() is None:
            self._proc.terminate()

    def silence(self):
        """Silence the horn without acknowledging the alarms."""
        self.silenced = True
        self.stop()

    # ---------------------------------------------------------------- logic
    def update(self, engine, now):
        """Call periodically from the GUI thread.  now: monotonic wall time [s]."""
        unacked = {a.d.tag: a.d.priority for a in engine.alarms.alarms.values()
                   if a.active and not a.acked and not a.shelved}
        new = set(unacked) - self._known_unacked
        self._known_unacked = set(unacked)
        if new:
            self.silenced = False
        # one-shot sounds from the event log (disruptions, trips)
        log = engine.log
        if self._log_serial is None:
            self._log_serial = log.serial
        if log.serial != self._log_serial:
            n_new = min(log.serial - self._log_serial, len(log.entries))
            self._log_serial = log.serial
            for e in log.entries[-n_new:]:
                if e.text.startswith("DISRUPTION"):
                    self.silenced = False
                    self.play("DISRUPTION", now)
                    self._last_play["HIGH"] = now      # let the klaxon finish first
                    return
                if e.source == "INTERLOCK" or ("trip" in e.text.lower() and e.severity == "ALARM"):
                    self.play("TRIP", now)
        if not unacked or self.silenced:
            return
        top = min(unacked.values())
        if new:
            new_top = min(unacked[t] for t in new)
            name = {1: "HIGH", 2: "MED"}.get(new_top, "LOW")
            self.play(name, now)
            return
        name = {1: "HIGH", 2: "MED"}.get(top)
        if name is not None and now - self._last_play.get(name, -1e9) >= self.REPEAT[name]:
            self.play(name, now)
