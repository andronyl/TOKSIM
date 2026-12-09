"""Superconducting magnet systems and cryoplant."""
from __future__ import annotations

import math

TF_OFF, TF_RAMP_UP, TF_AT_FIELD, TF_RAMP_DOWN, TF_DUMP, TF_FAULT = (
    "DE-ENERGISED", "RAMPING UP", "AT FIELD", "RAMPING DOWN", "FAST DISCHARGE", "QUENCH RECOVERY")


class MagnetSystem:
    def __init__(self, cfg):
        m = cfg.magnets
        self.cfg = cfg
        self.mcfg = m
        self.b_design = cfg.machine.b0
        self.tf_frac = 0.0
        self.tf_state = TF_OFF
        self.tf_temp = m.tf_op_temp
        self.recovery_timer = 0.0
        self.quench_count = 0
        # Central solenoid
        self.cs_flux_total = m.cs_flux
        self.cs_used = 0.0
        self.cs_v = 0.0
        self.vs_ok = True
        # Cryoplant
        self.cryo_avail = 1.0
        self.cryo_load = m.cryo_static
        self.cryo_removed = m.cryo_static
        self.events: list[tuple[str, str]] = []

    # ---------------------------------------------------------------- commands
    def energise(self):
        if self.tf_state in (TF_OFF, TF_RAMP_DOWN):
            self.tf_state = TF_RAMP_UP
            return True
        return False

    def deenergise(self):
        if self.tf_state in (TF_AT_FIELD, TF_RAMP_UP):
            self.tf_state = TF_RAMP_DOWN
            return True
        return False

    def force_quench(self):
        if self.tf_frac > 0.01 and self.tf_state != TF_DUMP:
            self._quench("quench detected on TF coil (injected)")

    def _quench(self, msg):
        self.tf_state = TF_DUMP
        self.quench_count += 1
        self.events.append(("ALARM", f"TF {msg} - fast discharge initiated"))

    # ---------------------------------------------------------------- properties
    @property
    def b0(self):
        return self.b_design * self.tf_frac

    @property
    def cs_remaining(self):
        return self.cs_flux_total - self.cs_used

    @property
    def cs_frac(self):
        return self.cs_remaining / self.cs_flux_total

    @property
    def tf_margin(self):
        return self.mcfg.tf_tcs - self.tf_temp

    # ---------------------------------------------------------------- dynamics
    def step(self, dt, p_neutron, v_cs, recharge: bool):
        m = self.mcfg
        ramp = dt / m.tf_ramp_time
        if self.tf_state == TF_RAMP_UP:
            self.tf_frac = min(1.0, self.tf_frac + ramp)
            if self.tf_frac >= 1.0:
                self.tf_state = TF_AT_FIELD
                self.events.append(("INFO", f"TF coils at field  B0={self.b0:.2f} T"))
        elif self.tf_state == TF_RAMP_DOWN:
            self.tf_frac = max(0.0, self.tf_frac - ramp)
            if self.tf_frac <= 0.0:
                self.tf_state = TF_OFF
                self.events.append(("INFO", "TF coils de-energised"))
        elif self.tf_state == TF_DUMP:
            self.tf_frac *= math.exp(-dt / m.tf_dump_tau)
            if self.tf_frac < 0.002:
                self.tf_frac = 0.0
                self.tf_state = TF_FAULT
                self.recovery_timer = 120.0
                self.events.append(("WARN", "TF fast discharge complete - quench recovery (120 s)"))
        elif self.tf_state == TF_FAULT:
            self.recovery_timer -= dt
            if self.recovery_timer <= 0 and self.tf_temp < m.tf_op_temp + 0.3:
                self.tf_state = TF_OFF
                self.events.append(("INFO", "TF quench recovery complete"))

        # CS flux
        self.cs_v = v_cs
        if v_cs > 0:
            self.cs_used += v_cs * dt
        elif v_cs < 0:
            self.cs_used = max(0.0, self.cs_used + v_cs * dt * 0.5)
        if recharge and self.cs_used > 0:
            self.cs_used = max(0.0, self.cs_used - m.cs_recharge_rate * dt)

        # cryogenic heat balance on the TF cold mass
        ramping = self.tf_state in (TF_RAMP_UP, TF_RAMP_DOWN)
        load = m.cryo_static * (0.5 + 0.5 * self.tf_frac) + m.nuclear_heating * p_neutron \
            + 0.4 * abs(v_cs) + (6.0 if ramping else 0.0) + (40.0 if self.tf_state == TF_DUMP else 0.0)
        cap = m.cryo_capacity * self.cryo_avail
        removed = min(cap, load + 150.0 * max(self.tf_temp - m.tf_op_temp, 0.0))
        self.cryo_load = load
        self.cryo_removed = removed
        self.tf_temp += (load - removed) / m.tf_heat_capacity * dt
        self.tf_temp = max(self.tf_temp, m.tf_op_temp)
        if self.tf_temp > m.tf_tcs and self.tf_frac > 0.05 and self.tf_state not in (TF_DUMP, TF_FAULT):
            self._quench(f"conductor temperature {self.tf_temp:.2f} K exceeded T_cs")

    def electric_power(self):
        m = self.mcfg
        cold = self.cryo_removed if self.cryo_avail > 0 else 0.0
        p_cryo = cold * m.cryo_cop / 1000.0 + 2.0
        p_ps = 2.0 + 0.8 * self.tf_frac + (25.0 if self.tf_state in (TF_RAMP_UP,) else 0.0)
        return p_cryo, p_ps
