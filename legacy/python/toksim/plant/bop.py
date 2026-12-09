"""Plasma-facing components, divertor, primary heat transport, power conversion,
electrical balance and the tritium fuel cycle."""
from __future__ import annotations

import math

from ..physics import geometry as geo
from ..physics import scalings as sc
from ..physics.constants import SECONDS_PER_YEAR

T_GRAM_PER_1E20 = 1.0e20 * 3.01604928 * 1.66053906660e-24     # g of tritium per 1e20 atoms


class Divertor:
    """Two-point-inspired 0-D divertor/SOL model with impurity-seeded detachment."""

    SEED_EFFECT = {"N": 1.0, "Ne": 1.3, "Ar": 1.8, "Kr": 2.2}

    def __init__(self, cfg):
        self.cfg = cfg
        b = cfg.blanket
        self.spread = b.divertor_spread
        self.q_limit = b.divertor_q_limit
        self.t_cool = b.divertor_t_cool
        self.lambda_q = 1e-3
        self.a_wet = 1.0
        self.f_rad = 0.0
        self.q_peak = 0.0
        self.t_surf = self.t_cool
        self.te_target = 0.0
        self.detached = "ATTACHED"
        self.marfe = False
        self.seed_eff = 0.0
        self.seed_inv = 0.0         # seeded impurity inventory in the divertor volume [1e20/s equiv.]
        self.w_source = 0.0
        self.erosion = 0.0          # micrometres (accumulated, accelerated)
        self.recryst_time = 0.0
        self.melt_events = 0

    def step(self, dt, p_sep, ip, n_sep, seed_rate, species, elm_energy, elm_hif):
        m = self.cfg.machine
        bp = geo.poloidal_field(max(ip, 0.05), m.a, m.kappa)
        self.lambda_q = sc.eich_lambda_q(bp)
        self.a_wet = 2.0 * math.pi * (m.R0 - 0.3 * m.a) * self.lambda_q * self.spread
        # seeded + intrinsic (deuterium, wall) radiation in the divertor volume
        psr = max(p_sep, 0.0) / m.R0
        s_req = 1.0 * (max(psr, 0.5) / 10.0) ** 1.6 / max(n_sep / 0.4, 0.15) ** 2
        self.seed_inv += (seed_rate - self.seed_inv) * min(1.0, dt / 2.0)
        x = self.seed_inv * self.SEED_EFFECT.get(species, 1.0) / max(s_req, 1e-6)
        self.seed_eff = x
        f_base = min(0.5, 0.15 + 0.35 * max(n_sep / 0.4, 0.0) ** 2 / (1.0 + psr / 10.0))
        self.f_rad = f_base + (0.97 - f_base) * (1.0 - math.exp(-x))
        p_target = max(p_sep, 0.0) * (1.0 - self.f_rad)
        self.q_peak = 0.67 * p_target / max(self.a_wet, 1e-3) + 0.05 * max(p_sep, 0.0) * self.f_rad / max(self.a_wet * 4, 1e-3)
        par = max(p_target, 0.0) / m.R0
        self.te_target = 2.0 + 90.0 * (par / 10.0) ** 1.2 / max(n_sep / 0.4, 0.15) ** 2
        self.te_target = min(self.te_target, 250.0)
        if self.f_rad > 0.9 or self.te_target < 5.0:
            self.detached = "DETACHED"
        elif self.f_rad > 0.75 or self.te_target < 15.0:
            self.detached = "PARTIAL"
        else:
            self.detached = "ATTACHED"
        self.marfe = x > 3.5 and p_sep > 1.0
        target_t = self.t_cool + 95.0 * self.q_peak
        self.t_surf += (target_t - self.t_surf) * min(1.0, dt / 1.5)
        # tungsten sputtering source towards the core [1e20/s]
        sputter = max(0.0, (self.te_target - 8.0) / 30.0) ** 1.5
        self.w_source = 3.0e-4 * (m.R0 / 6.2) * sputter * max(self.q_peak, 0.0) / 10.0
        self.erosion += sputter * self.q_peak * dt * 0.02
        if self.t_surf > 1300.0:
            self.recryst_time += dt
        events = []
        if elm_energy > 0 and elm_hif > 40.0:
            self.melt_events += 1
            events.append(("ALARM", f"ELM heat impact {elm_hif:.0f} MJ m^-2 s^-0.5 > 40: W surface melting"))
        melting = self.t_surf > 3420.0
        if melting and not getattr(self, "_melting", False):
            self.melt_events += 1
            events.append(("ALARM", "divertor target surface melting (steady state)"))
        self._melting = melting
        return events


class PrimaryHeatTransport:
    def __init__(self, cfg):
        b = cfg.blanket
        self.cfg = cfg
        self.t_in = b.t_in
        self.t_out = b.t_in
        self.flow_frac = 1.0
        self.flow_cp = b.p_th_design / max(b.t_out_design - b.t_in, 1.0)      # MW/K
        self.p_th = 0.0
        self.p_removed = 0.0
        self.turbine_state = "TURNING GEAR" if b.conversion else "NOT INSTALLED"
        self.p_gross = 0.0
        self.eta = 0.0
        self.e_gross = 0.0          # MWh

    def step(self, dt, p_th):
        b = self.cfg.blanket
        self.p_th = p_th
        fc = self.flow_cp * self.flow_frac
        self.p_removed = fc * (self.t_out - self.t_in)
        self.t_out += (p_th - self.p_removed) / b.heat_capacity * dt
        self.t_out = max(self.t_out, self.t_in)
        events = []
        if b.conversion:
            min_load = 0.25 * b.p_th_design
            if self.turbine_state != "ONLINE" and self.p_removed > min_load * 1.05:
                self.turbine_state = "ONLINE"
                events.append(("INFO", "turbine-generator synchronised to grid"))
            elif self.turbine_state == "ONLINE" and self.p_removed < min_load * 0.9:
                self.turbine_state = "STEAM BYPASS"
                events.append(("WARN", "turbine below minimum load - steam bypass, generator unloaded"))
            if self.turbine_state == "ONLINE":
                x = (self.t_out - b.t_in) / max(b.t_out_design - b.t_in, 1.0)
                self.eta = b.eta_design * min(max(0.6 + 0.4 * x, 0.5), 1.05)
                target = self.eta * self.p_removed
            else:
                self.eta = 0.0
                target = 0.0
            self.p_gross += (target - self.p_gross) * min(1.0, dt / 8.0)
            self.e_gross += self.p_gross * dt / 3600.0
        t_max = b.t_out_design + 0.25 * (b.t_out_design - b.t_in)
        if self.t_out > t_max:
            events.append(("ALARM", f"primary coolant outlet {self.t_out:.0f} C above limit {t_max:.0f} C"))
        return events

    def pump_power(self):
        return self.cfg.blanket.pump_frac * self.cfg.blanket.p_th_design * (0.3 + 0.7 * self.flow_frac ** 3) \
            + self.cfg.blanket.pump_frac * self.p_th


class TritiumPlant:
    def __init__(self, cfg):
        s = cfg.site
        self.cfg = cfg
        self.storage = s.t_storage
        self.in_vessel = 0.0
        self.processing = 0.0
        self.blanket = 0.0
        self.burned = 0.0
        self.bred = 0.0
        self.fed = 0.0
        self.processing_ok = True
        self.burn_rate = 0.0       # g/s
        self.feed_rate = 0.0
        self.breed_rate = 0.0

    def step(self, dt, t_feed_atoms20, s_fus20, tbr):
        s = self.cfg.site
        feed = t_feed_atoms20 * T_GRAM_PER_1E20
        burn = s_fus20 * T_GRAM_PER_1E20
        feed = min(feed, max(self.storage, 0.0) / dt)
        self.feed_rate = feed
        self.burn_rate = burn
        self.breed_rate = tbr * burn
        self.storage -= feed * dt
        retained = s.t_retention * feed * dt
        self.in_vessel += retained
        exhaust = max(feed * dt - burn * dt - retained, 0.0)
        self.processing += exhaust
        if self.processing_ok:
            ret = self.processing * min(1.0, dt / s.t_process_time)
            self.processing -= ret
            self.storage += ret
        self.blanket += self.breed_rate * dt
        ext = self.blanket * min(1.0, dt / s.t_extract_time)
        self.blanket -= ext
        self.storage += ext
        self.burned += burn * dt
        self.bred += self.breed_rate * dt
        self.fed += feed * dt

    @property
    def total(self):
        return self.storage + self.in_vessel + self.processing + self.blanket


class ComponentHealth:
    """Accumulated damage indicators (100% = as new)."""

    def __init__(self):
        self.first_wall = 100.0
        self.divertor = 100.0
        self.vessel = 100.0
        self.tf_coils = 100.0
        self.fluence = 0.0           # MW s / m^2 at the first wall
        self.disruptions = 0
        self.unmitigated = 0
        self.runaways = 0

    def dpa(self):
        return self.fluence / SECONDS_PER_YEAR * 10.0

    def apply_disruption(self, info, a_fw, w_th):
        self.disruptions += 1
        if info.get("mitigated"):
            self.first_wall -= 0.05 * w_th / max(a_fw, 1.0) * 10.0
        else:
            self.unmitigated += 1
            eps = 0.5 * w_th / max(0.1 * a_fw, 1.0)    # MJ/m^2 localised
            self.first_wall -= min(15.0, 2.0 * eps)
            self.divertor -= min(10.0, 1.0 * eps)
        if info.get("vde"):
            self.vessel -= 2.0 * (info.get("ip0", 0.0) / 15.0)
        if info.get("re"):
            self.runaways += 1
            self.first_wall -= 5.0 * (info.get("ip0", 0.0) / 15.0) ** 2
        self.clamp()

    def clamp(self):
        for k in ("first_wall", "divertor", "vessel", "tf_coils"):
            setattr(self, k, max(0.0, min(100.0, getattr(self, k))))
