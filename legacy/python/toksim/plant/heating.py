"""Auxiliary heating and current-drive systems (NBI, ECRH, ICRH)."""
from __future__ import annotations

import random

OFF, STANDBY, READY, INJECTING, TRIPPED = "OFF", "STANDBY", "READY", "INJECTING", "TRIPPED"


class HeatingSystem:
    """Generic multi-unit RF / beam system with power ramp limits, trips and
    automatic trip recovery."""

    def __init__(self, name, p_max, units, ramp_rate, eff, standby_frac, reset_time):
        self.name = name
        self.p_max = p_max
        self.units = max(1, units)
        self.units_ok = self.units
        self.ramp_rate = ramp_rate        # MW/s
        self.eff = eff
        self.standby_frac = standby_frac
        self.reset_time = reset_time
        self.enabled = True
        self.manual = False
        self.p_manual = 0.0
        self.p_request = 0.0              # from programme / PCS
        self.p = 0.0                      # delivered power [MW]
        self.state = STANDBY if p_max > 0 else OFF
        self.trip_timer = 0.0
        self.trip_reason = ""
        self.trip_count = 0
        self.energy = 0.0                 # MJ injected this pulse

    @property
    def available(self):
        return self.p_max * self.units_ok / self.units

    def setpoint(self):
        if not self.enabled or self.p_max <= 0:
            return 0.0
        return min(self.p_manual if self.manual else self.p_request, self.available)

    def trip(self, reason):
        if self.state == TRIPPED:
            return False
        self.state = TRIPPED
        self.trip_timer = self.reset_time
        self.trip_reason = reason
        self.trip_count += 1
        self.p = 0.0
        return True

    def step(self, dt, plasma_ok):
        events = []
        if self.p_max <= 0:
            self.state = OFF
            self.p = 0.0
            return events
        if self.state == TRIPPED:
            self.trip_timer -= dt
            self.p = 0.0
            if self.trip_timer <= 0:
                self.state = STANDBY
                events.append(f"{self.name} trip reset ({self.trip_reason})")
            return events
        if not self.enabled:
            self.state = OFF
            self.p = max(0.0, self.p - self.ramp_rate * dt * 4)
            return events
        sp = self.setpoint() if plasma_ok else 0.0
        if sp > self.p:
            self.p = min(sp, self.p + self.ramp_rate * dt)
        else:
            self.p = max(sp, self.p - self.ramp_rate * 2.0 * dt)
        self.state = INJECTING if self.p > 0.01 else (READY if plasma_ok else STANDBY)
        self.energy += self.p * dt
        return events

    def wallplug(self):
        if self.state == OFF:
            return 0.0
        standby = self.standby_frac * self.p_max / self.eff
        return standby + self.p / self.eff


class NBI(HeatingSystem):
    def __init__(self, cfg):
        h = cfg.heating
        super().__init__("NBI", h.nbi_max, h.nbi_units, 15.0, h.nbi_eff, h.standby_frac, 20.0)
        self.energy_kev = h.nbi_energy
        self.shine_limit = h.nbi_shine_limit
        self.shine = 0.0
        self._shine_timer = 0.0

    def check(self, dt, shine):
        self.shine = shine
        if self.p > 0.5 and shine > self.shine_limit:
            self._shine_timer += dt
            if self._shine_timer > 0.1:
                self._shine_timer = 0.0
                if self.trip(f"shine-through {shine * 100:.0f}% > {self.shine_limit * 100:.0f}%"):
                    return "NBI shine-through interlock: beams tripped"
        else:
            self._shine_timer = 0.0
        return None


class ECRH(HeatingSystem):
    def __init__(self, cfg):
        h = cfg.heating
        super().__init__("ECRH", h.ecrh_max, h.ecrh_units, 20.0, h.ecrh_eff, h.standby_frac, 8.0)
        self.freq = h.ecrh_freq
        self.rho_target = cfg.pulse.ecrh_rho
        self.rho = cfg.pulse.ecrh_rho     # actual mirror-steered deposition
        self.rho_auto = None              # PCS-requested location (NTM / sawtooth control)
        self.absorb = 1.0
        self._stray_timer = 0.0

    def steer(self, dt):
        tgt = self.rho_auto if self.rho_auto is not None else self.rho_target
        tgt = min(max(tgt, 0.0), 0.9)
        step = 0.25 * dt
        self.rho += max(-step, min(step, tgt - self.rho))

    def check(self, dt, absorb):
        self.absorb = absorb
        if self.p > 0.5 and absorb < 0.85:
            self._stray_timer += dt
            if self._stray_timer > 0.3:
                self._stray_timer = 0.0
                if self.trip(f"stray radiation, absorption {absorb * 100:.0f}%"):
                    return "ECRH stray-radiation interlock: gyrotrons tripped"
        else:
            self._stray_timer = 0.0
        return None


class ICRH(HeatingSystem):
    def __init__(self, cfg, rng: random.Random):
        h = cfg.heating
        super().__init__("ICRH", h.icrh_max, 2, 10.0, h.icrh_eff, h.standby_frac, 2.0)
        self.rng = rng
        self.coupling = 1.0
        self.vswr = 1.0

    def check(self, dt, coupling):
        self.coupling = coupling
        self.vswr = 1.0 + 1.6 * (1.0 - coupling)
        if self.p > 1.0:
            rate = 0.004 * (self.p / max(self.p_max, 1.0)) * (1.0 + 4.0 * max(0.0, self.vswr - 1.5))
            if self.rng.random() < rate * dt:
                if self.trip("antenna arc detected (VSWR)"):
                    return "ICRH arc detection trip"
        return None
