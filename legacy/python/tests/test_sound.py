import wave

import numpy as np

from toksim.ui import sound


def test_patterns_are_distinct_and_bounded():
    pats = sound._patterns()
    assert set(pats) == {"HIGH", "MED", "LOW", "DISRUPTION", "TRIP"}
    lengths = {k: len(v[0]) for k, v in pats.items()}
    assert len(set(lengths.values())) == len(lengths)
    for y, gain in pats.values():
        assert np.max(np.abs(y * gain)) <= 1.0


def test_wav_written(tmp_path):
    y, g = sound._patterns()["TRIP"]
    p = tmp_path / "t.wav"
    sound._write_wav(p, y, g)
    with wave.open(str(p)) as w:
        assert w.getframerate() == sound.RATE
        assert w.getnchannels() == 2
        assert w.getnframes() == len(y)


class _FakeAlarmDef:
    def __init__(self, tag, prio):
        self.tag, self.priority = tag, prio


class _FakeAlarm:
    def __init__(self, tag, prio):
        self.d = _FakeAlarmDef(tag, prio)
        self.active, self.acked, self.shelved = True, False, False


class _FakeEngine:
    def __init__(self):
        from toksim.control.alarms import EventLog

        class A:
            alarms = {}
        self.alarms = A()
        self.log = EventLog()


def test_annunciator_logic(monkeypatch, tmp_path):
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    monkeypatch.setenv("TOKSIM_AUDIO", "beep")
    beeps = []
    an = sound.Annunciator(beep_fallback=lambda: beeps.append(1))
    played = []
    monkeypatch.setattr(an, "play", lambda name, now=None: (played.append(name), an._last_play.__setitem__(name, now)))
    eng = _FakeEngine()
    an.update(eng, 0.0)
    assert played == []
    eng.alarms.alarms["X"] = _FakeAlarm("X", 1)
    an.update(eng, 1.0)
    assert played == ["HIGH"]
    an.update(eng, 2.0)
    assert played == ["HIGH"]                  # not yet time to repeat
    an.update(eng, 5.1)
    assert played == ["HIGH", "HIGH"]          # repeats every 4 s
    an.silence()
    an.update(eng, 20.0)
    assert played == ["HIGH", "HIGH"]          # silenced
    eng.alarms.alarms["Y"] = _FakeAlarm("Y", 3)
    an.update(eng, 21.0)
    assert played[-1] == "LOW"                 # new alarm re-arms the horn
    eng.log.add(22.0, "ALARM", "PLASMA", "DISRUPTION: test")
    an.update(eng, 22.0)
    assert played[-1] == "DISRUPTION"
