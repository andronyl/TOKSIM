"""Plasma Control System: feedback loops and supervisory logic."""
from __future__ import annotations

from dataclasses import dataclass, field


@dataclass
class PID:
    tag: str
    description: str
    kp: float
    ki: float
    kd: float = 0.0
    out_min: float = 0.0
    out_max: float = 1.0
    pv_unit: str = ""
    out_unit: str = ""
    normalise: bool = False       # error divided by |sp|
    reverse: bool = False         # output increases when pv > sp
    mode: str = "AUTO"            # AUTO | MAN
    active: bool = False          # enabled by sequencer
    sp: float = 0.0
    pv: float = 0.0
    out: float = 0.0
    man_out: float = 0.0
    integ: float = 0.0
    _prev_err: float = field(default=0.0, repr=False)

    def reset(self):
        self.integ = 0.0
        self._prev_err = 0.0

    def update(self, dt, sp, pv, ff=0.0):
        self.sp, self.pv = sp, pv
        if self.mode == "MAN":
            self.out = min(max(self.man_out, self.out_min), self.out_max)
            self.integ = self.out - ff
            return self.out
        if not self.active:
            self.out = min(max(ff, self.out_min), self.out_max)
            self.integ = 0.0
            return self.out
        err = (sp - pv)
        if self.reverse:
            err = -err
        if self.normalise:
            err /= max(abs(sp), 1e-6)
        deriv = (err - self._prev_err) / dt if dt > 0 else 0.0
        self._prev_err = err
        trial = ff + self.kp * err + self.integ + self.ki * err * dt + self.kd * deriv
        if self.out_min < trial < self.out_max or (trial >= self.out_max and err < 0) or (trial <= self.out_min and err > 0):
            self.integ += self.ki * err * dt
        self.out = min(max(ff + self.kp * err + self.integ + self.kd * deriv, self.out_min), self.out_max)
        return self.out


class PCS:
    """Holds the feedback loops; the engine supplies measurements and references."""

    def __init__(self, cfg, lp_nominal):
        h = cfg.heating
        f = cfg.fuelling
        from ..physics.geometry import plasma_volume
        vol = plasma_volume(cfg.machine.R0, cfg.machine.a, cfg.machine.kappa, cfg.machine.delta)
        kp_ip = 1.0e6 * lp_nominal / 1.0
        # density loop gains follow the particle replacement time, which scales with the
        # nominal energy confinement time (compact high-field devices need faster loops)
        from ..physics.scalings import tau_ipb98y2
        from ..physics.geometry import greenwald_density
        m, pu = cfg.machine, cfg.pulse
        p_nom = max(h.nbi_max + h.ecrh_max + h.icrh_max, 5.0)
        n_nom = pu.density_fg * greenwald_density(pu.ip_flattop, m.a)
        tau_nom = m.h98 * tau_ipb98y2(pu.ip_flattop, m.b0, p_nom, n_nom * 10.0, 2.5, m.R0, m.a / m.R0,
                                      vol / (2.0 * 3.141592653589793 ** 2 * m.R0 * m.a ** 2))
        tau_nom = min(max(tau_nom, 0.2), 4.0)
        self.tau_nom = tau_nom
        fuel_max = f.gas_max * 4.95 + f.pellet_size * f.pellet_max_hz
        self.loops = {
            "IP": PID("IP", "Plasma current -> CS loop voltage", kp_ip, kp_ip / 4.0, 0.0,
                      -cfg.magnets.cs_vmax, cfg.magnets.cs_vmax, "MA", "V"),
            "NE": PID("NE", "Line-avg density -> fuelling rate", 5.5 * vol / tau_nom, 4.0 * vol / tau_nom ** 2, 0.0,
                      0.0, fuel_max, "1e20/m3", "1e20/s"),
            "FT": PID("FT", "Tritium fraction -> T2 fuelling ratio", 1.5, 0.6, 0.0, 0.0, 1.0, "-", "-"),
            "PFUS": PID("PFUS", "Fusion power -> auxiliary heating scale", 0.6, 0.15, 0.0, 0.0, 1.0,
                        "MW", "-", normalise=True),
            "QDIV": PID("QDIV", "Divertor peak heat flux -> impurity seeding", 0.25 * f.seed_max, 0.06 * f.seed_max,
                        0.0, 0.0, f.seed_max, "MW/m2", "1e20/s", normalise=True, reverse=True),
        }
        self.ntm_control = True
        self.saw_control = False
        self.dms_armed = True
        self.dms_auto = True
        self.dms_threshold = 0.85
        self.dms_fired = False
        self.h_max = h

    def reset_pulse(self):
        for l in self.loops.values():
            l.reset()
            l.active = False
        self.dms_fired = False
