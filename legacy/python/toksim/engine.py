"""Plant simulation engine: integrates plasma, plant subsystems, the pulse
sequencer, plasma control system, diagnostics, interlocks and data archiving."""
from __future__ import annotations

import csv
import json
import math
import os
import pickle
import random
import time
from pathlib import Path

import numpy as np

from . import __version__
from .config import Config
from .control.alarms import Alarm, AlarmManager, EventLog, default_alarms
from .control.pcs import PCS
from .physics import geometry as geo
from .physics.plasma import Actuators, Plasma
from .plant.bop import ComponentHealth, Divertor, PrimaryHeatTransport, TritiumPlant
from .plant.fuelling import PA_M3_TO_ATOMS20, Fuelling
from .plant.heating import ECRH, ICRH, NBI
from .plant.magnets import TF_AT_FIELD, TF_DUMP, MagnetSystem

DT = 0.01
TREND_HZ = 10

# sequencer phases
IDLE, PRECHECK, PREFILL, BREAKDOWN, RAMP_UP, FLATTOP, RAMP_DOWN, TERMINATION, POST_DISR, DWELL = (
    "IDLE", "PRE-PULSE CHECK", "GAS PREFILL", "BREAKDOWN", "CURRENT RAMP-UP", "FLAT-TOP",
    "CURRENT RAMP-DOWN", "TERMINATION", "POST-DISRUPTION", "DWELL / CS RECHARGE")
PULSE_PHASES = (PRECHECK, PREFILL, BREAKDOWN, RAMP_UP, FLATTOP, RAMP_DOWN, TERMINATION)

FAULTS = {
    "nbi_source": "NBI: beam source fault (one unit out of service)",
    "nbi_trip": "NBI: high-voltage breakdown trip",
    "gyrotron": "ECRH: gyrotron failures (4 units)",
    "icrh_arc": "ICRH: antenna arc trip",
    "vs_ps": "PF: vertical stability power supply fault",
    "fringe": "DIAG: interferometer fringe jump",
    "valve": "FUEL: D2 gas valve failed open",
    "pellet": "FUEL: pellet injector jam",
    "cryo": "CRYO: main compressor trip (capacity 30%)",
    "pump": "PHTS: primary coolant pump trip (flow 50%)",
    "quench": "MAG: TF coil quench",
    "grid": "ELEC: loss of off-site power",
    "trit_proc": "TRITIUM: exhaust processing unavailable",
    "w_flake": "PFC: tungsten flake falls into plasma",
}

TREND_CHANNELS = [
    "ip", "ip_ref", "nbar", "ne_ref", "n_gw", "te0", "ti0", "te_ped", "w_th", "p_fus", "p_alpha",
    "p_aux", "p_nbi", "p_ec", "p_ic", "p_ohm", "p_rad", "p_sep", "p_lh", "q_plasma", "beta_n",
    "q95", "li", "q0", "v_loop", "v_cs", "f_ni", "zeff", "c_he", "c_w", "f_t", "q_div", "t_surf",
    "f_rad_div", "gas", "pellet_hz", "seed", "cs_frac", "tf_temp", "tf_margin", "b0", "cryo_load",
    "t_out", "p_th", "p_gross", "p_net", "p_recirc", "h98", "tau_e", "halpha", "risk", "hmode",
    "t_storage", "ntm_w", "vs_margin", "p_neut", "fg", "elm_freq", "pfus_ref", "q_div_ref", "rho_ec",
]


class Trend:
    """Fixed-capacity trend store that halves its resolution when full, so a
    multi-hour run never loses the start of the record."""

    def __init__(self, channels, capacity=24000):
        self.channels = list(channels)
        self.idx = {c: i for i, c in enumerate(self.channels)}
        self.cap = capacity
        self.t = np.zeros(capacity)
        self.y = np.zeros((len(self.channels), capacity))
        self.n = 0
        self.stride = 1
        self._skip = 0

    def append(self, t, values):
        self._skip += 1
        if self._skip < self.stride:
            return
        self._skip = 0
        if self.n >= self.cap:
            keep = self.n // 2
            self.t[:keep] = self.t[0:self.n:2][:keep]
            self.y[:, :keep] = self.y[:, 0:self.n:2][:, :keep]
            self.n = keep
            self.stride *= 2
        self.t[self.n] = t
        for c, i in self.idx.items():
            v = values.get(c, 0.0)
            self.y[i, self.n] = float(v) if v is not None else 0.0
        self.n += 1

    def get(self, ch, t_from=None):
        t = self.t[: self.n]
        y = self.y[self.idx[ch], : self.n]
        if t_from is not None and self.n:
            i0 = int(np.searchsorted(t, t_from))
            return t[i0:], y[i0:]
        return t, y


def data_dir() -> Path:
    base = os.environ.get("XDG_DATA_HOME") or os.path.join(os.path.expanduser("~"), ".local", "share")
    return Path(base) / "toksim"


class Engine:
    def __init__(self, cfg: Config, seed: int | None = None, archive: bool = True):
        self.archive_enabled = archive
        self.seed = seed if seed is not None else int(time.time()) & 0xFFFF
        self.reset(cfg)

    # ================================================================ setup
    def reset(self, cfg: Config | None = None):
        if cfg is not None:
            self.cfg = cfg.copy()
        cfg = self.cfg
        self.rng = random.Random(self.seed)
        self.t = 0.0
        self.pulse_no = 0
        self.plasma: Plasma | None = None
        self.nbi = NBI(cfg)
        self.ecrh = ECRH(cfg)
        self.icrh = ICRH(cfg, self.rng)
        self.fuel = Fuelling(cfg)
        self.mag = MagnetSystem(cfg)
        self.div = Divertor(cfg)
        self.pht = PrimaryHeatTransport(cfg)
        self.trit = TritiumPlant(cfg)
        self.health = ComponentHealth()
        lp = geo.plasma_inductance(cfg.machine.R0, cfg.machine.a, cfg.machine.kappa, 0.85)
        self.pcs = PCS(cfg, lp)
        self.log = EventLog()
        self.alarms = AlarmManager(default_alarms(cfg), self.log)
        self.trend = Trend(TREND_CHANNELS)
        self.faults: set[str] = set()
        self.phase = IDLE
        self.phase_t = 0.0
        self.auto_cycle = False
        self.stop_reason = ""
        self.refs = dict(ip=0.0, ip_rate=0.0, ne=0.0, pfus=cfg.pulse.pfus_target, q_div=cfg.pulse.q_div_target, ft=cfg.pulse.tritium_frac)
        self.prog = dict(nbi=0.0, ecrh=0.0, icrh=0.0)
        self.v_cs = 0.0
        self.meas: dict = {}
        self.v: dict = {}
        self.pulses: list[dict] = []
        self.cur_pulse: dict | None = None
        self.grid_lost = False
        self.fringe_offset = 0.0
        self._trend_acc = 0.0
        self._halpha_peak = 0.0
        self._pfus_scale = 1.0
        self._last_disr = None
        self._seed_cmd = 0.0
        self._fast = False
        self._fg_cmd = 0.5
        self._t_out_hi = False
        self._elm_hif_last = 0.0
        self.a_fw = cfg.machine.first_wall_area or 1.1 * geo.plasma_surface(cfg.machine.R0, cfg.machine.a, cfg.machine.kappa)
        self.step_count = 0
        self.wall_time_per_step = 0.0
        self._snapshot_defaults()
        self.log.add(0.0, "INFO", "SYSTEM", f"TOKSIM {__version__} initialised: {cfg.machine.name} ({cfg.source})")

    def _snapshot_defaults(self):
        self.v = dict(plasma=False, pulse_active=False)
        self._update_snapshot()

    # ================================================================ commands
    def cmd(self, name, *args):
        fn = getattr(self, "cmd_" + name)
        return fn(*args)

    def cmd_tf_energise(self):
        if self.grid_lost:
            return self._reject("TF energise refused: no off-site power")
        if self.mag.energise():
            self.log.add(self.t, "INFO", "MAGNETS", "TF energisation started")
            return True
        return self._reject(f"TF energise refused in state {self.mag.tf_state}")

    def cmd_tf_deenergise(self):
        if self.phase in PULSE_PHASES:
            return self._reject("TF ramp-down refused: pulse in progress")
        if self.mag.deenergise():
            self.log.add(self.t, "INFO", "MAGNETS", "TF de-energisation started")
            return True
        return self._reject("TF already de-energised")

    def precheck(self):
        c = self.cfg
        checks = [
            ("TF coils at field", self.mag.tf_state == TF_AT_FIELD),
            ("CS flux >= 95% charged", self.mag.cs_frac >= 0.95),
            ("TF temperature margin >= 1.0 K", self.mag.tf_margin >= 1.0),
            ("vertical stability supply available", self.mag.vs_ok),
            ("off-site power available", not self.grid_lost),
            ("tritium storage sufficient", c.pulse.tritium_frac <= 0 or self.trit.storage > 20.0),
            ("first wall / divertor health >= 20%", min(self.health.first_wall, self.health.divertor) >= 20.0),
            ("no pulse in progress", self.phase in (IDLE, DWELL) or self.phase == PRECHECK),
        ]
        return checks

    def cmd_start_pulse(self):
        if self.phase not in (IDLE,):
            return self._reject(f"start refused: sequencer in {self.phase}")
        failed = [n for n, ok in self.precheck() if not ok]
        if failed:
            return self._reject("pre-pulse check failed: " + "; ".join(failed))
        self.pulse_no += 1
        self._set_phase(PRECHECK)
        self.pcs.reset_pulse()
        self.nbi.energy = self.ecrh.energy = self.icrh.energy = 0.0
        self.cur_pulse = dict(pulse=self.pulse_no, t_start=self.t, scenario=self.cfg.machine.name,
                              max_ip=0.0, max_pfus=0.0, max_q=0.0, max_w=0.0, e_fus=0.0, e_aux=0.0,
                              t_flattop=0.0, elms=0, disruption="", reason="", h_mode_time=0.0, burn_t=0.0)
        self.log.add(self.t, "INFO", "SEQUENCER", f"pulse {self.pulse_no} started")
        return True

    def cmd_soft_stop(self, reason="operator request"):
        if self.phase in (RAMP_UP, FLATTOP):
            self.stop_reason = reason
            self._set_phase(RAMP_DOWN)
            self.log.add(self.t, "WARN", "SEQUENCER", f"soft stop: {reason}")
            return True
        if self.phase in (PRECHECK, PREFILL, BREAKDOWN):
            self._abort_no_plasma(f"pulse aborted before plasma: {reason}")
            return True
        return False

    def cmd_fast_shutdown(self, reason="operator request"):
        if self.plasma is not None and self.plasma.alive and self.phase in (RAMP_UP, FLATTOP, RAMP_DOWN):
            self.stop_reason = "FAST SHUTDOWN: " + reason
            self._fast = True
            self._set_phase(RAMP_DOWN)
            self.log.add(self.t, "ALARM", "SEQUENCER", f"FAST SHUTDOWN: {reason}")
            return True
        return self.cmd_soft_stop(reason)

    def cmd_dms_fire(self):
        if self.plasma is not None and self.plasma.alive and self.plasma.disrupt is None:
            self.pcs.dms_fired = True
            self.log.add(self.t, "ALARM", "DMS", "disruption mitigation system fired (manual)")
            return True
        return False

    def cmd_dms_arm(self, on: bool):
        self.pcs.dms_armed = bool(on)
        self.log.add(self.t, "INFO", "DMS", "DMS armed" if on else "DMS disarmed")

    def cmd_inject_fault(self, name):
        if name not in FAULTS:
            return self._reject(f"unknown fault {name}")
        self.log.add(self.t, "WARN", "INSTRUCTOR", f"fault injected: {FAULTS[name]}")
        if name == "nbi_source":
            self.nbi.units_ok = max(0, self.nbi.units_ok - 1)
        elif name == "nbi_trip":
            self.nbi.trip("HV breakdown in accelerator")
        elif name == "gyrotron":
            self.ecrh.units_ok = max(0, self.ecrh.units_ok - 4)
        elif name == "icrh_arc":
            self.icrh.trip("antenna arc detected (VSWR)")
        elif name == "vs_ps":
            self.mag.vs_ok = False
        elif name == "fringe":
            self.fringe_offset = 0.35 * (1 if self.rng.random() < 0.5 else -1)
        elif name == "valve":
            self.fuel.d2.stuck_open = True
        elif name == "pellet":
            self.fuel.pellets.jammed = True
        elif name == "cryo":
            self.mag.cryo_avail = 0.3
        elif name == "pump":
            self.pht.flow_frac = 0.5
        elif name == "quench":
            self.mag.force_quench()
        elif name == "grid":
            self.grid_lost = True
            for h in (self.nbi, self.ecrh, self.icrh):
                h.trip("loss of power")
            self.mag.cryo_avail = 0.0
        elif name == "trit_proc":
            self.trit.processing_ok = False
        elif name == "w_flake":
            if self.plasma is not None and self.plasma.alive:
                self.plasma.n_w += 0.02 * self.plasma.vol / 830.0 * 8.0
        self.faults.add(name)
        return True

    def cmd_clear_faults(self):
        self.nbi.units_ok = self.nbi.units
        self.ecrh.units_ok = self.ecrh.units
        self.mag.vs_ok = True
        self.fringe_offset = 0.0
        self.fuel.d2.stuck_open = False
        self.fuel.pellets.jammed = False
        self.mag.cryo_avail = 1.0
        self.pht.flow_frac = 1.0
        self.grid_lost = False
        self.trit.processing_ok = True
        self.faults.clear()
        self.log.add(self.t, "INFO", "INSTRUCTOR", "all injected faults cleared")
        return True

    def cmd_maintenance(self):
        if self.phase in PULSE_PHASES:
            return self._reject("maintenance refused: pulse in progress")
        self.health = ComponentHealth()
        self.div.erosion = 0.0
        self.div.melt_events = 0
        self.div.recryst_time = 0.0
        self.trit.in_vessel *= 0.1
        self.log.add(self.t, "INFO", "MAINTENANCE", "in-vessel components replaced / wall conditioned")
        return True

    def _reject(self, msg):
        self.log.add(self.t, "WARN", "SEQUENCER", msg)
        return False

    def _set_phase(self, ph):
        if ph != self.phase:
            self.phase = ph
            self.phase_t = 0.0
            if ph != IDLE:
                self.log.add(self.t, "INFO", "SEQUENCER", f"phase -> {ph}")

    # ================================================================ sequencer
    def _sequencer(self, dt):
        p = self.cfg.pulse
        pl = self.plasma
        self.phase_t += dt
        fast = getattr(self, "_fast", False)
        if self.phase == PRECHECK:
            if self.phase_t >= 1.0:
                self._set_phase(PREFILL)
        elif self.phase == PREFILL:
            self.fuel.prefill_pa = min(5e-3, self.fuel.prefill_pa + 5e-3 * dt / 0.8)
            if self.phase_t >= 1.0:
                self._set_phase(BREAKDOWN)
        elif self.phase == BREAKDOWN:
            # breakdown needs E_phi ~ 0.35 V/m along the toroidal loop
            self.v_cs = min(0.6 * self.cfg.magnets.cs_vmax, 0.35 * 2.0 * math.pi * self.cfg.machine.R0)
            if self.phase_t >= 0.6:
                assist = self.ecrh.available > 1.5 and self.ecrh.enabled and self.ecrh.state != "TRIPPED"
                p_ok = 0.97 if assist else 0.75
                if self.mag.b0 < 0.8 * self.cfg.machine.b0:
                    p_ok *= 0.2
                if self.rng.random() < p_ok:
                    self.plasma = Plasma(self.cfg, seed=self.rng.randrange(1 << 30))
                    ng = geo.greenwald_density(p.ip_breakdown, self.cfg.machine.a)
                    self.plasma.t = self.t
                    self.plasma.initiate(p.ip_breakdown, 0.3 * ng, self.mag.b0, p.tritium_frac, self.fuel.seed_species)
                    self.plasma.dms_fired = False
                    self.refs["ip"] = p.ip_breakdown
                    self.fuel.prefill_pa = 0.0
                    self.log.add(self.t, "INFO", "SEQUENCER",
                                 f"breakdown and burn-through achieved{' (EC-assisted)' if assist else ''}: Ip={p.ip_breakdown:.2f} MA")
                    self._fast = False
                    self.stop_reason = ""
                    self._set_phase(RAMP_UP)
                    self._fg_cmd = min(p.density_fg, 0.5)
                    for k in ("IP", "NE", "FT"):
                        self.pcs.loops[k].active = True
                else:
                    self._abort_no_plasma("breakdown failed: no current formation")
        elif self.phase == RAMP_UP:
            self.refs["ip_rate"] = p.ip_ramp_rate
            self.refs["ip"] = min(p.ip_flattop, self.refs["ip"] + p.ip_ramp_rate * dt)
            if self.refs["ip"] >= p.ip_flattop and pl is not None and abs(pl.ip - p.ip_flattop) < 0.03 * p.ip_flattop:
                self.refs["ip_rate"] = 0.0
                self._set_phase(FLATTOP)
                self.pcs.loops["PFUS"].active = p.pfus_control
                self.pcs.loops["QDIV"].active = p.seeding
        elif self.phase == FLATTOP:
            self.refs["ip_rate"] = 0.0
            if self.phase_t >= p.flattop:
                self.stop_reason = "programmed end of flat-top"
                self._set_phase(RAMP_DOWN)
            elif self.mag.cs_frac < 0.06:
                self.stop_reason = "CS flux exhausted"
                self.log.add(self.t, "WARN", "SEQUENCER", "CS flux below reserve - automatic soft stop")
                self._set_phase(RAMP_DOWN)
        elif self.phase == RAMP_DOWN:
            rate = p.ip_rampdown_rate * (4.0 if fast else 1.0)
            self.refs["ip_rate"] = -rate
            self.refs["ip"] = max(0.0, self.refs["ip"] - rate * dt)
            self.pcs.loops["PFUS"].active = False
            self.fuel.pump_avail = 3.0
            if pl is not None and pl.alive and pl.ip < max(0.15, 0.2 * p.ip_flattop):
                pl.alive = False
                pl.terminated_reason = "controlled termination (soft landing)"
                self.fuel.pump_avail = 1.0
                self._plasma_ended()
        elif self.phase == POST_DISR:
            if self.phase_t >= 10.0:
                self._set_phase(DWELL)
        elif self.phase == DWELL:
            if self.mag.cs_frac >= 0.999 and self.phase_t >= 15.0:
                self._set_phase(IDLE)
        elif self.phase == IDLE:
            if self.auto_cycle and self.phase_t > 2.0:
                if all(ok for _, ok in self.precheck()):
                    self.cmd_start_pulse()

        # density reference & heating programme
        if pl is not None and pl.alive and self.phase in (RAMP_UP, FLATTOP, RAMP_DOWN):
            ng_ref = geo.greenwald_density(max(self.refs["ip"], 0.1), self.cfg.machine.a)
            frac = min(1.0, self.refs["ip"] / p.ip_flattop)
            if self.phase == RAMP_UP:
                fg = 0.35 + (min(p.density_fg, 0.5) - 0.35) * frac ** 2
            elif self.phase == FLATTOP:
                # H-mode access is made at reduced density (lower P_LH); the density is then
                # raised to the programmed value once the edge barrier is established
                if pl.mode == "H":
                    self._fg_cmd = min(p.density_fg, self._fg_cmd + 0.02 * dt)
                else:
                    self._fg_cmd = min(self._fg_cmd, max(0.45, min(p.density_fg, 0.5)))
                fg = self._fg_cmd
            else:
                # density is ramped down ahead of the current to stay clear of the Greenwald limit
                fg = min(self._fg_cmd, 0.25 + (min(p.density_fg, 0.85) - 0.25) * frac ** 2)
            self.refs["ne"] = fg * ng_ref
            heat_on = frac >= p.heating_at
            if self.phase == RAMP_DOWN:
                hscale = 0.0 if fast else max(0.0, (frac - 0.3) / 0.7)
            elif self.phase == RAMP_UP:
                hscale = min(1.0, max(0.0, (frac - p.heating_at) / max(1e-3, 1.0 - p.heating_at) * 2.0 + 0.3)) if heat_on else 0.0
            else:
                hscale = 1.0
            scale = self._pfus_scale if self.pcs.loops["PFUS"].active else 1.0
            # beams are held off until the density keeps shine-through below 60% of the limit
            nbar = self.meas.get("nbar", 0.0)
            lam = 0.15 * (self.nbi.energy_kev / 100.0) ** 0.8
            shine_est = math.exp(-max(nbar, 1e-3) * 2.6 * self.cfg.machine.a / lam)
            nbi_ok = shine_est < 0.6 * self.nbi.shine_limit
            self.prog = dict(nbi=p.nbi * hscale * scale if nbi_ok else 0.0,
                             ecrh=p.ecrh * hscale if heat_on or self.phase != RAMP_UP else 0.0,
                             icrh=p.icrh * hscale * scale)
        else:
            self.prog = dict(nbi=0.0, ecrh=0.0, icrh=0.0)
            self.refs["ne"] = 0.0

    def _abort_no_plasma(self, msg):
        self.log.add(self.t, "WARN", "SEQUENCER", msg)
        self.fuel.prefill_pa = 0.0
        self.v_cs = 0.0
        if self.cur_pulse is not None:
            self.cur_pulse["reason"] = msg
            self._finish_pulse()
        self._set_phase(DWELL)

    # ================================================================ PCS
    def _pcs(self, dt):
        pl = self.plasma
        loops = self.pcs.loops
        m = self.meas
        fuel_rate = 0.0
        tfrac = self.refs["ft"]
        seed = 0.0
        if pl is not None and pl.alive and pl.disrupt is None and self.phase in (RAMP_UP, FLATTOP, RAMP_DOWN):
            lp = pl.out.get("lp", 1e-5)
            ff = m.get("v_loop", 0.0) + lp * 1e6 * self.refs["ip_rate"]
            v = loops["IP"].update(dt, self.refs["ip"], m["ip"], ff)
            if self.mag.cs_remaining <= 0 and v > 0:
                v = 0.0
            self.v_cs = v
            fuel_rate = loops["NE"].update(dt, self.refs["ne"], m["nbar"])
            if self.refs["ft"] > 0:
                tfrac = loops["FT"].update(dt, self.refs["ft"], m["f_t"], ff=self.refs["ft"])
            else:
                tfrac = 0.0
            self._pfus_scale = loops["PFUS"].update(dt, self.refs["pfus"], m["p_fus"], 0.0) if loops["PFUS"].active else 1.0
            seed = loops["QDIV"].update(dt, self.refs["q_div"], m["q_div"]) if self.cfg.pulse.seeding else 0.0
            # supervisory ECRH steering: NTM suppression has priority, then sawtooth pacing
            rho_auto = None
            if self.pcs.ntm_control and pl.ntm["m"]:
                q_res = pl.ntm["m"] / pl.ntm["n"]
                rho_auto = pl.rho_of_q(q_res, pl.out.get("q95", 3.0))
                if rho_auto is not None:
                    self.ecrh.p_request = max(self.prog["ecrh"], self.ecrh.available)
            elif self.pcs.saw_control and pl.out.get("rho_q1", 0) > 0.05:
                rho_auto = pl.out["rho_q1"]
            self.ecrh.rho_auto = rho_auto
            # DMS
            if self.pcs.dms_armed and self.pcs.dms_auto and not self.pcs.dms_fired:
                if m.get("risk", 0.0) > self.pcs.dms_threshold or (pl.ntm["locked"] and self.t - pl.ntm["lock_t"] > 0.8):
                    self.pcs.dms_fired = True
                    self.log.add(self.t, "ALARM", "DMS", f"DMS auto-fire: disruption predictor {m.get('risk', 0):.2f}")
        else:
            if self.phase not in (BREAKDOWN,):
                self.v_cs = 0.0
            for l in loops.values():
                l.pv = 0.0
            self.ecrh.rho_auto = None
        # fuel allocation
        mode = self.cfg.pulse.fuel_mode
        if self.phase != FLATTOP:
            mode = "gas"           # pellets are only used for core fuelling at flat-top
        pel = self.fuel.pellets
        if mode == "pellet":
            pel.freq_cmd = 0.9 * fuel_rate / pel.size
            gas = 0.1 * fuel_rate
        elif mode == "mixed":
            pel.freq_cmd = 0.5 * fuel_rate / pel.size
            gas = 0.5 * fuel_rate
        else:
            pel.freq_cmd = 0.0
            gas = fuel_rate
        if pel.jammed or not pel.enabled:
            gas = fuel_rate
        pel.tfrac = tfrac
        gas_pam3 = gas / PA_M3_TO_ATOMS20
        self.fuel.d2.cmd = gas_pam3 * (1.0 - tfrac)
        self.fuel.t2.cmd = gas_pam3 * tfrac
        self.fuel.seed.cmd = seed / PA_M3_TO_ATOMS20 * 2.0
        self._seed_cmd = seed

    # ================================================================ step
    def step(self):
        t0 = time.perf_counter()
        dt = DT
        self.t += dt
        cfg = self.cfg
        pl = self.plasma
        plasma_on = pl is not None and pl.alive and pl.disrupt is None

        self._sequencer(dt)
        self._pcs(dt)

        # heating systems
        for h, key in ((self.nbi, "nbi"), (self.ecrh, "ecrh"), (self.icrh, "icrh")):
            if h is not self.ecrh or h.rho_auto is None:
                h.p_request = self.prog[key]
            for msg in h.step(dt, plasma_on and not self.grid_lost):
                self.log.add(self.t, "INFO", "H&CD", msg)
        self.ecrh.steer(dt)
        if self.phase == BREAKDOWN and self.ecrh.available > 1.5 and self.ecrh.enabled and self.ecrh.state != "TRIPPED":
            self.ecrh.p = min(2.0, self.ecrh.available)

        gas_atoms, gas_tfrac, seed_atoms, pellets = self.fuel.step(dt)

        # plasma
        p_neut = 0.0
        events = []
        if pl is not None and pl.alive:
            act = Actuators(
                v_loop=self.v_cs, p_nbi=self.nbi.p, e_nbi=self.nbi.energy_kev, p_ec=self.ecrh.p,
                rho_ec=self.ecrh.rho, f_ec=self.ecrh.freq, p_ic=self.icrh.p, gas=gas_atoms,
                gas_tfrac=gas_tfrac, pellets=pellets, seed=seed_atoms, seed_species=self.fuel.seed_species,
                pump=self.fuel.pump, rmp=cfg.pulse.rmp, b0=self.mag.b0, vs_ok=self.mag.vs_ok,
                dms_fire=self.pcs.dms_fired and pl.disrupt is None,
            )
            pl.set_w_source(self.div.w_source)
            pl.set_marfe(self.div.marfe)
            if self.mag.tf_state == TF_DUMP and pl.disrupt is None:
                pl.trigger_disruption("TF fast discharge", events)
            events += pl.step(dt, act)
            p_neut = pl.out.get("p_neut", 0.0)
            for e in events:
                self.log.add(self.t, e.severity, "PLASMA", e.message)
                if e.kind == "DISRUPTION":
                    self._last_disr = dict(e.data)
                    if self.cur_pulse is not None:
                        self.cur_pulse["disruption"] = e.data.get("cause", "")
                    self._set_phase(TERMINATION)
                    for h in (self.nbi, self.ecrh, self.icrh):
                        h.p = 0.0
            self.nbi_msg = self.nbi.check(dt, pl.out.get("shine", 0.0)) if plasma_on else None
            for sysm, val in ((self.nbi, pl.out.get("shine", 0.0)), (self.ecrh, pl.out.get("ec_absorb", 1.0)),
                              (self.icrh, pl.out.get("ic_coupling", 1.0))):
                if sysm is self.nbi:
                    msg = self.nbi_msg
                else:
                    msg = sysm.check(dt, val) if plasma_on else None
                if msg:
                    self.log.add(self.t, "ALARM", "INTERLOCK", msg)
            if not pl.alive:
                self._plasma_ended()

        # magnets & cryo
        self.mag.step(dt, p_neut, self.v_cs, recharge=self.phase in (DWELL, IDLE, POST_DISR))
        for sev, msg in self.mag.events:
            self.log.add(self.t, sev, "MAGNETS", msg)
        self.mag.events.clear()

        # divertor and plasma-facing components
        po = pl.out if (pl is not None and pl.alive) else {}
        elm_e = pl.elm_dump_energy if pl is not None else 0.0
        elm_hif = pl.last_elm_hif if (pl is not None and elm_e > 0) else 0.0
        if pl is not None:
            pl.elm_dump_energy = 0.0
        melts_before = self.div.melt_events
        for sev, msg in self.div.step(dt, po.get("p_sep", 0.0), po.get("ip", 0.0), po.get("n_sep", 0.0),
                                      self._seed_cmd if po else 0.0, self.fuel.seed_species, elm_e, elm_hif):
            self.log.add(self.t, sev, "DIVERTOR", msg)
        self._halpha_peak = max(self._halpha_peak, elm_e)
        self._elm_hif_last = elm_hif if elm_e > 0 else getattr(self, "_elm_hif_last", 0.0) * math.exp(-dt / 0.5)
        self.health.divertor -= 0.5 * (self.div.melt_events - melts_before)
        if self.div.t_surf > 1300.0:
            self.health.divertor -= 0.02 * dt
        if self.div.t_surf > 3420.0:
            self.health.divertor -= 1.0 * dt
        self.health.clamp()

        # primary heat transport / BoP
        p_th = 0.0
        if po:
            p_th = cfg.blanket.multiplication * po.get("p_neut", 0.0) + po.get("p_alpha", 0.0) \
                + po.get("p_aux_abs", 0.0) + po.get("p_ohm", 0.0) + self.nbi.p * po.get("shine", 0.0)
        for sev, msg in self.pht.step(dt, p_th):
            if sev != "ALARM":
                self.log.add(self.t, sev, "BOP", msg)
        self._t_out_hi = self.pht.t_out > cfg.blanket.t_out_design + 0.25 * (cfg.blanket.t_out_design - cfg.blanket.t_in)
        if self.grid_lost and self.pht.turbine_state == "ONLINE":
            self.pht.turbine_state = "TRIPPED"
            self.log.add(self.t, "ALARM", "BOP", "turbine trip on grid loss")

        # tritium
        t_feed = 0.0
        if self.phase in PULSE_PHASES or (pl is not None and pl.alive):
            t_feed = gas_atoms * gas_tfrac + sum(a * tf for a, tf, _ in pellets) / dt
        self.trit.step(dt, t_feed, po.get("s_fus", 0.0), cfg.blanket.tbr)

        # neutron fluence
        a_fw = cfg.machine.first_wall_area or 1.1 * geo.plasma_surface(cfg.machine.R0, cfg.machine.a, cfg.machine.kappa)
        self.a_fw = a_fw
        self.health.fluence += p_neut * 0.8 / a_fw * dt

        # off-site power loss forces shutdown
        if self.grid_lost and plasma_on and self.phase in (RAMP_UP, FLATTOP):
            self.cmd_fast_shutdown("loss of off-site power")
        if self.mag.cryo_avail < 1.0 and plasma_on and self.mag.tf_margin < 0.6 and self.phase in (RAMP_UP, FLATTOP):
            self.cmd_soft_stop("TF temperature margin low")
        if self.pht.flow_frac < 1.0 and plasma_on and self._t_out_hi and self.phase in (RAMP_UP, FLATTOP):
            self.cmd_fast_shutdown("primary coolant temperature high")

        self._diagnostics(dt)
        self._update_snapshot()
        self.alarms.evaluate(self.t, self.v, dt)
        self._pulse_stats(dt)

        self._trend_acc += dt
        if self._trend_acc >= 1.0 / TREND_HZ - 1e-9:
            self._trend_acc = 0.0
            self.v["halpha"] = self.v.get("halpha_base", 0.0) + self._halpha_peak
            self._halpha_peak = 0.0
            self.trend.append(self.t, self.v)
        self.step_count += 1
        el = time.perf_counter() - t0
        self.wall_time_per_step += (el - self.wall_time_per_step) * 0.02

    def advance(self, seconds):
        n = int(round(seconds / DT))
        for _ in range(n):
            self.step()

    # ================================================================ pulse end
    def _plasma_ended(self):
        pl = self.plasma
        reason = pl.terminated_reason
        disr = reason.startswith("disruption")
        if disr and self._last_disr is not None:
            info = self._last_disr
            info["mitigated"] = pl.disrupt.get("mitigated", info.get("mitigated")) if pl.disrupt else info.get("mitigated")
            self.health.apply_disruption(info, getattr(self, "a_fw", 700.0), info.get("w_tq", 0.0))
        self.log.add(self.t, "WARN" if disr else "INFO", "SEQUENCER", f"plasma terminated: {reason}")
        if self.cur_pulse is not None:
            self.cur_pulse["reason"] = reason if not self.stop_reason or disr else f"{reason} ({self.stop_reason})"
        self._finish_pulse()
        self.v_cs = 0.0
        self._fast = False
        for h in (self.nbi, self.ecrh, self.icrh):
            h.p = 0.0
        self._set_phase(POST_DISR if disr else DWELL)

    def _pulse_stats(self, dt):
        cp = self.cur_pulse
        pl = self.plasma
        if cp is None or pl is None or not pl.alive:
            return
        o = pl.out
        cp["max_ip"] = max(cp["max_ip"], o.get("ip", 0.0))
        cp["max_pfus"] = max(cp["max_pfus"], o.get("p_fus", 0.0))
        # Q statistic is based on 1 s averages so that heating trips do not give spurious peaks
        self._q_avg = getattr(self, "_q_avg", 0.0)
        self._q_avg += (o.get("q_plasma", 0.0) - self._q_avg) * min(1.0, dt / 1.0)
        if self.phase == FLATTOP:
            cp["max_q"] = max(cp["max_q"], self._q_avg)
        cp["max_w"] = max(cp["max_w"], o.get("w_th", 0.0))
        cp["e_fus"] += o.get("p_fus", 0.0) * dt / 1000.0
        cp["e_aux"] += (self.nbi.p + self.ecrh.p + self.icrh.p) * dt / 1000.0
        cp["elms"] = pl.elm_count
        if self.phase == FLATTOP:
            cp["t_flattop"] += dt
        if o.get("mode") == "H":
            cp["h_mode_time"] += dt
        if o.get("q_plasma", 0) > 5:
            cp["burn_t"] += dt

    def _finish_pulse(self):
        cp = self.cur_pulse
        if cp is None:
            return
        cp["t_end"] = self.t
        cp["duration"] = self.t - cp["t_start"]
        cp["e_gross_mwh"] = self.pht.e_gross
        self.pulses.append(cp)
        self.cur_pulse = None
        if self.archive_enabled:
            try:
                self._archive(cp)
            except OSError as exc:
                self.log.add(self.t, "WARN", "ARCHIVE", f"pulse archive write failed: {exc}")

    def _archive(self, cp):
        d = data_dir() / "pulses"
        d.mkdir(parents=True, exist_ok=True)
        stem = d / f"pulse_{cp['pulse']:05d}_{time.strftime('%Y%m%dT%H%M%S')}"
        with open(str(stem) + ".json", "w") as fh:
            json.dump(cp, fh, indent=1, default=float)
        self.export_csv(str(stem) + ".csv", t_from=cp["t_start"] - 1.0)
        cp["archive"] = str(stem)
        self.log.add(self.t, "INFO", "ARCHIVE", f"pulse {cp['pulse']} archived to {stem}.csv")

    def export_csv(self, path, t_from=None):
        tr = self.trend
        t, _ = tr.get("ip", t_from)
        cols = [tr.get(c, t_from)[1] for c in tr.channels]
        with open(path, "w", newline="") as fh:
            w = csv.writer(fh)
            w.writerow(["time_s"] + tr.channels)
            for i in range(len(t)):
                w.writerow([f"{t[i]:.3f}"] + [f"{c[i]:.6g}" for c in cols])

    # ================================================================ diagnostics
    def _diagnostics(self, dt):
        pl = self.plasma
        g = self.rng.gauss
        m = {}
        if pl is not None and pl.alive and pl.out:
            o = pl.out
            m["ip"] = o["ip"] * (1 + 0.002 * g(0, 1))
            m["nbar"] = max(0.0, o["nbar"] * (1 + 0.01 * g(0, 1)) + self.fringe_offset)
            m["fringe_jump"] = self.fringe_offset != 0.0
            m["te0"] = o["te0"] * (1 + 0.03 * g(0, 1))
            m["ti0"] = o["ti0"] * (1 + 0.05 * g(0, 1))
            m["p_rad"] = o["p_rad"] * (1 + 0.05 * g(0, 1))
            m["p_fus"] = o["p_fus"] * (1 + 0.03 * g(0, 1))
            m["w_th"] = o["w_th"] * (1 + 0.02 * g(0, 1))
            m["v_loop"] = o["v_loop"] + 0.002 * g(0, 1)
            m["f_t"] = min(1.0, max(0.0, o["f_t"] + 0.01 * g(0, 1)))
            m["zeff"] = o["zeff"] * (1 + 0.08 * g(0, 1))
            m["q95"] = o["q95"] * (1 + 0.02 * g(0, 1))
            m["beta_n"] = o["beta_n"] * (1 + 0.03 * g(0, 1))
            # disruption predictor (proximity-to-boundary composite)
            lim = self.cfg.machine.beta_n_limit
            terms = [
                (o["fg"] - 0.9) / 0.2 if o["ip"] > 0.2 * self.cfg.machine.ip_max else 0.0,
                (o["beta_n"] / lim - 0.8) / 0.2,
                (2.6 - o["q95"]) / 0.6,
                (o["ntm_w"] / pl.a) / 0.07 if o["ntm"].startswith("2/1") else 0.0,
                1.0 if o["locked"] else 0.0,
                -o["vs_margin"] / 0.1 + 0.3 if o["vs_margin"] < 0.03 else 0.0,
                (o["p_rad"] / max(o["p_heat"], 1e-3) - 0.95) / 0.25 if o["p_heat"] > 5 else 0.0,
                0.95 if not self.mag.vs_ok else 0.0,
            ]
            m["risk"] = float(min(1.0, max(0.0, max(terms))))
        else:
            m = dict(ip=pl.ip if pl is not None else 0.0, nbar=0.0, te0=0.0, ti0=0.0, p_rad=0.0, p_fus=0.0,
                     w_th=0.0, v_loop=0.0, f_t=0.0, zeff=0.0, q95=0.0, beta_n=0.0, risk=0.0,
                     fringe_jump=self.fringe_offset != 0.0)
        m["q_div"] = self.div.q_peak * (1 + 0.05 * g(0, 1))
        m["t_surf"] = self.div.t_surf + 5 * g(0, 1)
        self.meas = m

    # ================================================================ snapshot
    def _update_snapshot(self):
        pl = self.plasma
        alive = pl is not None and pl.alive
        o = pl.out if (pl is not None and pl.out) else {}
        cfg = self.cfg
        v = {}
        keys = ["q95", "fg", "beta_n", "ntm", "locked", "vs_margin", "p_heat", "p_rad", "zeff", "c_w", "c_he",
                "mode", "p_sep", "p_lh", "nbar", "te0", "ti0", "te_ped", "w_th", "p_fus", "p_alpha", "p_ohm",
                "q_plasma", "li", "q0", "v_loop", "f_ni", "f_t", "h98", "tau_e", "ntm_w", "p_neut", "n_gw",
                "elm_freq", "ip", "tau98", "beta_t", "beta_p", "i_bs", "i_nbcd", "i_eccd", "n_sep", "ne0", "ti_ped",
                "ne_ped", "p_brem", "p_line", "p_sync", "c_seed", "dil", "shine", "ec_absorb", "ic_coupling",
                "rho_nb", "elm_dw", "elm_count", "saw_period", "saw_count", "alpha_ped", "alpha_crit",
                "rho_q1", "rho_q32", "rho_q21", "kappa_lim", "s_fus", "gamma_out", "fuel_in", "n_min_lh", "r_p",
                "tau_sd", "p_aux_abs", "lp", "n_e_tot"]
        for k in keys:
            v[k] = o.get(k, 0.0 if k not in ("ntm", "mode") else ("-" if k == "ntm" else "-"))
        if not alive:
            for k in ("p_fus", "p_alpha", "p_neut", "w_th", "q_plasma", "p_heat", "p_rad", "p_sep", "beta_n", "nbar",
                      "te0", "ti0", "p_ohm", "elm_freq"):
                v[k] = 0.0
            v["mode"] = "-" if pl is None or pl.disrupt is None or not alive else "DIS"
            v["locked"] = False
            v["ntm"] = "-"
            v["vs_margin"] = 1.0
            if pl is not None and pl.disrupt is not None and pl.ip > 0:
                v["ip"] = pl.ip
            elif not alive:
                v["ip"] = pl.ip if (pl is not None and pl.disrupt is not None) else 0.0
        v["plasma"] = alive
        v["pulse_active"] = self.phase in PULSE_PHASES
        v["phase"] = self.phase
        v["pulse_no"] = self.pulse_no
        v["t"] = self.t
        v["ip_ref"] = self.refs["ip"] if v["pulse_active"] else 0.0
        v["ne_ref"] = self.refs["ne"]
        v["pfus_ref"] = self.refs["pfus"] if self.pcs.loops["PFUS"].active else 0.0
        v["q_div_ref"] = self.refs["q_div"]
        v["risk"] = self.meas.get("risk", 0.0)
        v["p_nbi"], v["p_ec"], v["p_ic"] = self.nbi.p, self.ecrh.p, self.icrh.p
        v["p_aux"] = self.nbi.p + self.ecrh.p + self.icrh.p
        v["nbi_state"], v["ecrh_state"], v["icrh_state"] = self.nbi.state, self.ecrh.state, self.icrh.state
        v["ecrh_units_ok"], v["ecrh_units"] = self.ecrh.units_ok, self.ecrh.units
        v["rho_ec"] = self.ecrh.rho
        v["v_cs"] = self.v_cs
        v["gas"] = self.fuel.d2.q + self.fuel.t2.q
        v["gas_d2"], v["gas_t2"] = self.fuel.d2.q, self.fuel.t2.q
        v["pellet_hz"] = self.fuel.pellets.freq
        v["seed"] = getattr(self, "_seed_cmd", 0.0)
        v["halpha_base"] = 0.02 * v["gas"] / max(cfg.fuelling.gas_max, 1) + (0.05 if alive else 0.0)
        v["cs_frac"] = self.mag.cs_frac
        v["cs_remaining"] = self.mag.cs_remaining
        v["tf_temp"], v["tf_margin"], v["tf_state"] = self.mag.tf_temp, self.mag.tf_margin, self.mag.tf_state
        v["tf_on"] = self.mag.tf_frac > 0.05
        v["b0"] = self.mag.b0
        v["vs_ok"] = self.mag.vs_ok
        v["cryo_load"] = self.mag.cryo_load
        v["cryo_cap"] = cfg.magnets.cryo_capacity * self.mag.cryo_avail
        v["cryo_avail"] = self.mag.cryo_avail
        v["q_div"] = self.div.q_peak
        v["t_surf"] = self.div.t_surf
        v["f_rad_div"] = self.div.f_rad
        v["te_target"] = self.div.te_target
        v["detach"] = self.div.detached
        v["lambda_q"] = self.div.lambda_q
        v["a_wet"] = self.div.a_wet
        v["elm_hif"] = getattr(self, "_elm_hif_last", 0.0)
        v["t_out"] = self.pht.t_out
        v["t_in"] = self.pht.t_in
        v["p_th"] = self.pht.p_th
        v["p_gross"] = self.pht.p_gross
        v["turbine"] = self.pht.turbine_state
        v["flow_frac"] = self.pht.flow_frac
        v["t_out_hi"] = getattr(self, "_t_out_hi", False)
        # electrical balance
        p_hcd = self.nbi.wallplug() + self.ecrh.wallplug() + self.icrh.wallplug()
        p_cryo, p_mps = self.mag.electric_power()
        p_pump = self.pht.pump_power()
        p_cs = abs(self.v_cs * v["ip"]) * 1.5
        recirc = dict(hcd=p_hcd, cryo=p_cryo, magnets=p_mps + p_cs, pumps=p_pump,
                      tritium=cfg.site.tritium_plant, base=cfg.site.base_load)
        if self.grid_lost:
            recirc = {k: 0.0 for k in recirc}
            recirc["base"] = 0.2 * cfg.site.base_load     # emergency diesel supplied
        v["recirc"] = recirc
        v["p_recirc"] = sum(recirc.values())
        v["p_net"] = v["p_gross"] - v["p_recirc"]
        v["q_eng"] = v["p_gross"] / max(v["p_recirc"], 1e-3)
        v["grid_lost"] = self.grid_lost
        v["valve_stuck"] = self.fuel.d2.stuck_open
        v["pellet_jam"] = self.fuel.pellets.jammed
        v["fringe_jump"] = self.fringe_offset != 0.0
        v["t_storage"] = self.trit.storage
        v["t_invessel"] = self.trit.in_vessel
        v["t_proc_ok"] = self.trit.processing_ok
        v["h_fw"], v["h_div"] = self.health.first_wall, self.health.divertor
        v["hmode"] = 1.0 if v["mode"] == "H" else 0.0
        a_fw = getattr(self, "a_fw", 700.0)
        v["nwl"] = v["p_neut"] * 0.8 / a_fw
        self.v = v

    # ================================================================ persistence
    def __getstate__(self):
        # alarm definitions hold condition closures; persist alarm state by tag and
        # rebuild the definitions from the configuration on restore
        st = self.__dict__.copy()
        am = st.pop("alarms")
        st["_alarm_state"] = dict(
            pending=dict(am._pending), serial=am.serial,
            items=[(tag, a.t_raised, a.active, a.acked, a.shelved, a.t_cleared) for tag, a in am.alarms.items()])
        return st

    def __setstate__(self, st):
        a_state = st.pop("_alarm_state", None)
        self.__dict__.update(st)
        am = AlarmManager(default_alarms(self.cfg), self.log)
        if a_state:
            defs = {d.tag: d for d in am.defs}
            for tag, t_raised, active, acked, shelved, t_cleared in a_state["items"]:
                if tag in defs:
                    am.alarms[tag] = Alarm(defs[tag], t_raised, active, acked, shelved, t_cleared)
            am._pending = dict(a_state["pending"])
            am.serial = a_state["serial"]
        self.alarms = am

    def save_state(self, path):
        with open(path, "wb") as fh:
            pickle.dump(self, fh, protocol=pickle.HIGHEST_PROTOCOL)

    @staticmethod
    def load_state(path) -> "Engine":
        with open(path, "rb") as fh:
            eng = pickle.load(fh)
        if not isinstance(eng, Engine):
            raise ValueError("not a TOKSIM state file")
        return eng
