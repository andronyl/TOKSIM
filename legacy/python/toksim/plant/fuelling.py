"""Fuelling, impurity seeding and exhaust pumping hardware."""
from __future__ import annotations

PA_M3_TO_ATOMS20 = 4.95   # 1 Pa m^3 of D2/T2 at 293 K -> 4.95e20 atoms


class GasValve:
    def __init__(self, name, q_max, tau=0.15):
        self.name = name
        self.q_max = q_max         # Pa m^3/s
        self.tau = tau
        self.cmd = 0.0
        self.q = 0.0
        self.stuck_open = False
        self.manual = False
        self.q_manual = 0.0

    def step(self, dt):
        cmd = self.q_manual if self.manual else self.cmd
        if self.stuck_open:
            cmd = self.q_max
        cmd = min(max(cmd, 0.0), self.q_max)
        self.q += (cmd - self.q) * min(1.0, dt / self.tau)
        return self.q


class PelletInjector:
    def __init__(self, cfg):
        f = cfg.fuelling
        self.size = f.pellet_size       # 1e20 atoms
        self.f_max = f.pellet_max_hz
        self.speed = f.pellet_speed
        self.freq_cmd = 0.0
        self.manual = False
        self.freq_manual = 0.0
        self.enabled = True
        self.jammed = False
        self.tfrac = 0.5
        self.count = 0
        self._phase = 0.0
        self.freq = 0.0

    def step(self, dt):
        f = self.freq_manual if self.manual else self.freq_cmd
        f = min(max(f, 0.0), self.f_max)
        if not self.enabled or self.jammed:
            f = 0.0
        self.freq = f
        self._phase += f * dt
        fired = []
        while self._phase >= 1.0:
            self._phase -= 1.0
            fired.append((self.size, self.tfrac, self.speed))
            self.count += 1
        return fired


class Fuelling:
    def __init__(self, cfg):
        f = cfg.fuelling
        self.d2 = GasValve("GV-D2", f.gas_max)
        self.t2 = GasValve("GV-T2", f.gas_max * 0.5)
        self.seed = GasValve("GV-SEED", f.seed_max / PA_M3_TO_ATOMS20 * 2, tau=0.3)
        self.seed_species = cfg.pulse.seed_species
        self.pellets = PelletInjector(cfg)
        self.pump_nominal = f.pump_speed
        self.pump_avail = 1.0
        self.prefill_pa = 0.0          # torus pressure [Pa]

    def step(self, dt):
        q_d = self.d2.step(dt)
        q_t = self.t2.step(dt)
        q_s = self.seed.step(dt)
        pellets = self.pellets.step(dt)
        gas_atoms = (q_d + q_t) * PA_M3_TO_ATOMS20
        tfrac = q_t / (q_d + q_t) if (q_d + q_t) > 1e-9 else 0.5
        seed_atoms = q_s * PA_M3_TO_ATOMS20 * 0.5     # seeding gases quoted per molecule-equivalent
        return gas_atoms, tfrac, seed_atoms, pellets

    @property
    def pump(self):
        return self.pump_nominal * self.pump_avail
