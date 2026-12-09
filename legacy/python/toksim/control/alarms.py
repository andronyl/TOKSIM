"""Alarm handling (ISA-18.2 style states) and the plant event log."""
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable

PRIORITY_NAME = {1: "HIGH", 2: "MED", 3: "LOW"}


@dataclass
class AlarmDef:
    tag: str
    priority: int
    group: str
    text: str
    cond: Callable[[dict], bool]
    delay: float = 0.0


@dataclass
class Alarm:
    d: AlarmDef
    t_raised: float
    active: bool = True
    acked: bool = False
    shelved: bool = False
    t_cleared: float | None = None

    @property
    def state(self):
        if self.shelved:
            return "SHELVED"
        if self.active:
            return "ACTIVE/ACK" if self.acked else "ACTIVE/UNACK"
        return "RTN/UNACK"


@dataclass
class LogEntry:
    t: float
    severity: str
    source: str
    text: str


class EventLog:
    def __init__(self, maxlen=5000):
        self.entries: list[LogEntry] = []
        self.maxlen = maxlen
        self.serial = 0

    def add(self, t, severity, source, text):
        self.entries.append(LogEntry(t, severity, source, text))
        self.serial += 1
        if len(self.entries) > self.maxlen:
            del self.entries[: len(self.entries) - self.maxlen]


class AlarmManager:
    def __init__(self, defs: list[AlarmDef], log: EventLog):
        self.defs = defs
        self.log = log
        self.alarms: dict[str, Alarm] = {}
        self._pending: dict[str, float] = {}
        self.serial = 0

    def evaluate(self, t, snap, dt):
        for d in self.defs:
            try:
                on = bool(d.cond(snap))
            except (KeyError, TypeError, ZeroDivisionError):
                on = False
            a = self.alarms.get(d.tag)
            if on:
                if a is not None and a.active:
                    continue
                self._pending[d.tag] = self._pending.get(d.tag, 0.0) + dt
                if self._pending[d.tag] >= d.delay:
                    self._pending.pop(d.tag, None)
                    if a is not None and a.shelved:
                        a.active = True
                        continue
                    self.alarms[d.tag] = Alarm(d, t)
                    self.serial += 1
                    self.log.add(t, "ALARM" if d.priority == 1 else "WARN", d.group, f"[{d.tag}] {d.text}")
            else:
                self._pending.pop(d.tag, None)
                if a is not None and a.active:
                    a.active = False
                    a.t_cleared = t
                    self.serial += 1
                    self.log.add(t, "INFO", d.group, f"[{d.tag}] returned to normal")
                    if a.acked or a.shelved:
                        del self.alarms[d.tag]

    def ack(self, tag):
        a = self.alarms.get(tag)
        if a is None:
            return
        a.acked = True
        self.serial += 1
        if not a.active:
            del self.alarms[tag]

    def ack_all(self):
        for tag in list(self.alarms):
            self.ack(tag)

    def shelve(self, tag, on=True):
        a = self.alarms.get(tag)
        if a is not None:
            a.shelved = on
            a.acked = True
            self.serial += 1

    def sorted(self):
        return sorted(self.alarms.values(), key=lambda a: (a.d.priority, -a.t_raised))

    def counts(self):
        unack = sum(1 for a in self.alarms.values() if not a.acked and not a.shelved)
        hi = sum(1 for a in self.alarms.values() if a.active and a.d.priority == 1 and not a.shelved)
        return len(self.alarms), unack, hi


def default_alarms(cfg) -> list[AlarmDef]:
    pl = lambda s: s["plasma"]   # noqa: E731
    return [
        AlarmDef("PL-Q95-LO", 1, "PLASMA", "q95 below 2.5 - kink stability margin low", lambda s: pl(s) and s["q95"] < 2.5, 0.2),
        AlarmDef("PL-FGW-HI", 2, "PLASMA", "Greenwald fraction above 0.95", lambda s: pl(s) and s["fg"] > 0.95, 0.5),
        AlarmDef("PL-FGW-HIHI", 1, "PLASMA", "Greenwald fraction above 1.05 - density limit", lambda s: pl(s) and s["fg"] > 1.05, 0.2),
        AlarmDef("PL-BETAN-HI", 1, "PLASMA", "beta_N above 90% of stability limit",
                 lambda s: pl(s) and s["beta_n"] > 0.9 * cfg.machine.beta_n_limit, 0.2),
        AlarmDef("PL-NTM", 2, "MHD", "neoclassical tearing mode active", lambda s: pl(s) and s["ntm"] != "-", 0.3),
        AlarmDef("PL-LOCKED", 1, "MHD", "locked mode detected", lambda s: pl(s) and s["locked"], 0.0),
        AlarmDef("PL-VS", 1, "MHD", "vertical stability margin exhausted", lambda s: pl(s) and s["vs_margin"] < 0.0, 0.0),
        AlarmDef("PL-DISR-RISK", 1, "MHD", "disruption predictor above alarm threshold", lambda s: pl(s) and s["risk"] > 0.5, 0.1),
        AlarmDef("PL-PRAD-HI", 2, "PLASMA", "core radiated fraction above 70%",
                 lambda s: pl(s) and s["p_heat"] > 5 and s["p_rad"] > 0.7 * s["p_heat"], 1.0),
        AlarmDef("PL-ZEFF-HI", 3, "PLASMA", "Z_eff above 2.2", lambda s: pl(s) and s["zeff"] > 2.2, 2.0),
        AlarmDef("PL-W-ACC", 2, "PLASMA", "tungsten concentration above 3e-5 (accumulation)", lambda s: pl(s) and s["c_w"] > 3e-5, 1.0),
        AlarmDef("PL-HE-HI", 3, "PLASMA", "helium ash fraction above 6%", lambda s: pl(s) and s["c_he"] > 0.06, 2.0),
        AlarmDef("PL-HL-RISK", 3, "PLASMA", "P_sep within 10% of L-H threshold in H-mode",
                 lambda s: pl(s) and s["mode"] == "H" and s["p_sep"] < 1.1 * s["p_lh"], 2.0),
        AlarmDef("DIV-Q-HI", 2, "DIVERTOR", "divertor peak heat flux above 80% of limit",
                 lambda s: s["q_div"] > 0.8 * cfg.blanket.divertor_q_limit, 1.0),
        AlarmDef("DIV-Q-HIHI", 1, "DIVERTOR", "divertor peak heat flux above design limit",
                 lambda s: s["q_div"] > cfg.blanket.divertor_q_limit, 0.5),
        AlarmDef("DIV-TSURF", 1, "DIVERTOR", "W target surface above recrystallisation (1300 C)", lambda s: s["t_surf"] > 1300, 0.5),
        AlarmDef("DIV-ELM", 2, "DIVERTOR", "ELM transient heat impact above W melt threshold", lambda s: s["elm_hif"] > 40, 0.0),
        AlarmDef("HCD-NBI-TRIP", 2, "H&CD", "NBI tripped", lambda s: s["nbi_state"] == "TRIPPED"),
        AlarmDef("HCD-ECRH-TRIP", 2, "H&CD", "ECRH tripped", lambda s: s["ecrh_state"] == "TRIPPED"),
        AlarmDef("HCD-ICRH-TRIP", 3, "H&CD", "ICRH tripped", lambda s: s["icrh_state"] == "TRIPPED"),
        AlarmDef("HCD-GYRO-OOS", 3, "H&CD", "gyrotron(s) out of service", lambda s: s["ecrh_units_ok"] < s["ecrh_units"]),
        AlarmDef("MAG-TF-MARGIN", 2, "MAGNETS", "TF temperature margin below 0.8 K", lambda s: s["tf_on"] and s["tf_margin"] < 0.8, 0.5),
        AlarmDef("MAG-TF-QUENCH", 1, "MAGNETS", "TF coil quench / fast discharge", lambda s: s["tf_state"] == "FAST DISCHARGE"),
        AlarmDef("MAG-CS-FLUX", 2, "MAGNETS", "CS flux below 10% of swing", lambda s: s["pulse_active"] and s["cs_frac"] < 0.10, 0.5),
        AlarmDef("MAG-VS-PS", 1, "MAGNETS", "vertical stability power supply fault", lambda s: not s["vs_ok"]),
        AlarmDef("CRYO-LOAD", 2, "CRYO", "cryoplant load above 90% of available capacity",
                 lambda s: s["cryo_load"] > 0.9 * s["cryo_cap"], 1.0),
        AlarmDef("CRYO-COMP", 1, "CRYO", "cryoplant compressor trip - capacity reduced", lambda s: s["cryo_avail"] < 1.0),
        AlarmDef("FUEL-VALVE", 1, "FUELLING", "gas valve GV-D2 failed open", lambda s: s["valve_stuck"]),
        AlarmDef("FUEL-PELLET", 2, "FUELLING", "pellet injector jammed", lambda s: s["pellet_jam"]),
        AlarmDef("DIAG-INTERF", 2, "DIAGNOSTICS", "interferometer fringe-jump detected (density signal suspect)",
                 lambda s: s["fringe_jump"], 0.0),
        AlarmDef("PHT-TOUT", 1, "PRIMARY HTS", "primary coolant outlet temperature high", lambda s: s["t_out_hi"]),
        AlarmDef("PHT-PUMP", 1, "PRIMARY HTS", "primary coolant pump trip - flow reduced", lambda s: s["flow_frac"] < 1.0),
        AlarmDef("ELEC-GRID", 1, "ELECTRICAL", "loss of off-site power", lambda s: s["grid_lost"]),
        AlarmDef("TRIT-STORE", 2, "TRITIUM", "tritium storage inventory below 100 g", lambda s: s["t_storage"] < 100.0, 1.0),
        AlarmDef("TRIT-INVES", 2, "TRITIUM", "in-vessel tritium inventory above administrative limit",
                 lambda s: s["t_invessel"] > cfg.site.t_invessel_limit),
        AlarmDef("TRIT-PROC", 2, "TRITIUM", "exhaust processing unavailable", lambda s: not s["t_proc_ok"]),
        AlarmDef("PFC-HEALTH", 2, "PFC", "plasma-facing component health below 50%",
                 lambda s: min(s["h_fw"], s["h_div"]) < 50.0),
    ]
