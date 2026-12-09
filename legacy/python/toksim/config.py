"""Plant configuration: machine description, subsystems and pulse programme.

Configurations are read from TOML files (see toksim/scenarios).  Every field has a
default so a scenario file only needs to specify what differs.
"""
from __future__ import annotations

import copy
import dataclasses
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

SCENARIO_DIR = Path(__file__).parent / "scenarios"


@dataclass
class MachineCfg:
    name: str = "UNNAMED"
    description: str = ""
    R0: float = 6.2                 # major radius [m]
    a: float = 2.0                  # minor radius [m]
    kappa: float = 1.70             # elongation (kappa_a)
    delta: float = 0.33             # triangularity
    kappa_max: float = 1.85         # max controllable elongation at li=0.85
    b0: float = 5.3                 # design toroidal field on axis [T]
    ip_max: float = 17.0            # max plasma current [MA]
    h98: float = 1.0                # H-mode confinement quality factor
    beta_n_limit: float = 3.5       # ideal-wall-free beta_N limit
    alpha_crit: float = 1.10        # peeling-ballooning limit coefficient
    wall_reflectivity: float = 0.6
    first_wall_area: float = 0.0    # 0 -> 1.1 x plasma surface
    lowz_species: str = "Be"
    lowz_conc: float = 0.01
    t_cq_min_ms: float = 50.0


@dataclass
class MagnetCfg:
    tf_type: str = "LTS"            # LTS (Nb3Sn, 4.5 K) or HTS (REBCO, 20 K)
    tf_op_temp: float = 4.5         # [K]
    tf_tcs: float = 6.5             # current-sharing temperature [K]
    tf_ramp_time: float = 45.0      # [s], compressed
    tf_dump_tau: float = 11.0       # fast-discharge time constant [s]
    tf_stored_energy: float = 41.0  # [GJ]
    tf_heat_capacity: float = 900.0  # effective cold-mass heat capacity [kJ/K]
    cs_flux: float = 300.0          # usable CS+PF flux swing [Wb]
    cs_vmax: float = 20.0           # max loop voltage from CS [V]
    cs_recharge_rate: float = 2.5   # [Wb/s]
    cryo_capacity: float = 75.0     # kW at operating temperature
    cryo_static: float = 30.0       # static + PF/CS AC load [kW]
    nuclear_heating: float = 0.030  # kW to cold mass per MW neutron power
    cryo_cop: float = 250.0         # W(electric) per W(cold)


@dataclass
class HeatingCfg:
    nbi_max: float = 33.0           # [MW]
    nbi_energy: float = 1000.0      # [keV]
    nbi_units: int = 2
    nbi_eff: float = 0.35           # wall-plug efficiency
    nbi_shine_limit: float = 0.12   # interlock limit on shine-through fraction
    ecrh_max: float = 20.0
    ecrh_freq: float = 170.0        # [GHz]
    ecrh_units: int = 24            # gyrotrons
    ecrh_eff: float = 0.40
    icrh_max: float = 20.0
    icrh_eff: float = 0.55
    standby_frac: float = 0.06      # standby draw as fraction of max wall-plug power


@dataclass
class FuellingCfg:
    gas_max: float = 400.0          # [Pa m^3/s]
    pellet_size: float = 30.0       # [1e20 atoms]
    pellet_max_hz: float = 16.0
    pellet_speed: float = 300.0     # [m/s]
    pump_speed: float = 1.0         # relative cryopump throughput
    seed_max: float = 2.0           # [1e20 atoms/s]
    he_tau_ratio: float = 5.0       # tau_He* / tau_E at nominal pumping


@dataclass
class BlanketCfg:
    multiplication: float = 1.18    # blanket energy multiplication
    tbr: float = 0.0                # tritium breeding ratio (0 = no breeding blanket)
    coolant: str = "H2O"
    t_in: float = 100.0             # coolant inlet [C]
    t_out_design: float = 150.0     # coolant outlet at nominal power [C]
    p_th_design: float = 1000.0     # nominal thermal power [MW]
    heat_capacity: float = 1200.0   # primary system thermal inertia [MJ/K]
    conversion: bool = False        # power conversion system installed
    eta_design: float = 0.33        # gross thermal efficiency at design point
    pump_frac: float = 0.02         # coolant pumping power fraction of thermal
    divertor_spread: float = 100.0  # effective wetted-area multiplier (flux exp x tilt x S)
    divertor_q_limit: float = 10.0  # steady-state target limit [MW/m^2]
    divertor_t_cool: float = 120.0  # [C]


@dataclass
class SiteCfg:
    base_load: float = 60.0         # [MW] HVAC, buildings, diagnostics, control
    tritium_plant: float = 15.0     # [MW]
    t_storage: float = 3000.0       # initial tritium in storage [g]
    t_invessel_limit: float = 700.0  # administrative in-vessel retention limit [g]
    t_retention: float = 0.002      # fraction of fuelled tritium retained in vessel
    t_process_time: float = 900.0   # exhaust reprocessing residence time [s] (compressed)
    t_extract_time: float = 1800.0  # breeder extraction residence time [s] (compressed)


@dataclass
class PulseCfg:
    ip_flattop: float = 15.0        # [MA]
    ip_breakdown: float = 0.5       # current at end of initiation [MA]
    ip_ramp_rate: float = 0.25      # [MA/s]
    ip_rampdown_rate: float = 0.20  # [MA/s]
    flattop: float = 400.0          # [s]
    density_fg: float = 0.85        # line-average density as Greenwald fraction
    tritium_frac: float = 0.5
    nbi: float = 33.0               # [MW] requested at flattop
    ecrh: float = 20.0
    icrh: float = 20.0
    ecrh_rho: float = 0.35
    heating_at: float = 0.6         # heating starts when Ip reaches this fraction of flattop
    fuel_mode: str = "gas"          # gas | pellet | mixed
    seeding: bool = True
    seed_species: str = "Ne"
    q_div_target: float = 7.0       # [MW/m^2] seeding controller setpoint
    rmp: bool = False
    pfus_control: bool = False
    pfus_target: float = 500.0      # [MW]


@dataclass
class Config:
    machine: MachineCfg = field(default_factory=MachineCfg)
    magnets: MagnetCfg = field(default_factory=MagnetCfg)
    heating: HeatingCfg = field(default_factory=HeatingCfg)
    fuelling: FuellingCfg = field(default_factory=FuellingCfg)
    blanket: BlanketCfg = field(default_factory=BlanketCfg)
    site: SiteCfg = field(default_factory=SiteCfg)
    pulse: PulseCfg = field(default_factory=PulseCfg)
    source: str = "<defaults>"

    def copy(self) -> "Config":
        return copy.deepcopy(self)

    def to_dict(self) -> dict:
        d = dataclasses.asdict(self)
        d.pop("source", None)
        return d


_SECTIONS = {
    "machine": MachineCfg, "magnets": MagnetCfg, "heating": HeatingCfg,
    "fuelling": FuellingCfg, "blanket": BlanketCfg, "site": SiteCfg, "pulse": PulseCfg,
}


class ConfigError(ValueError):
    pass


def from_dict(data: dict, source: str = "<dict>") -> Config:
    cfg = Config(source=source)
    for key, value in data.items():
        if key not in _SECTIONS:
            raise ConfigError(f"{source}: unknown section [{key}]")
        section = getattr(cfg, key)
        names = {f.name: f for f in dataclasses.fields(section)}
        for k, v in value.items():
            if k not in names:
                raise ConfigError(f"{source}: unknown key '{k}' in [{key}]")
            target_type = type(getattr(section, k))
            if target_type is float and isinstance(v, int):
                v = float(v)
            if not isinstance(v, target_type):
                raise ConfigError(f"{source}: [{key}].{k} expects {target_type.__name__}, got {type(v).__name__}")
            setattr(section, k, v)
    return cfg


def load(path: str | Path) -> Config:
    path = Path(path)
    with path.open("rb") as fh:
        data = tomllib.load(fh)
    return from_dict(data, source=str(path))


def builtin_scenarios() -> dict[str, Path]:
    return {p.stem: p for p in sorted(SCENARIO_DIR.glob("*.toml"))}


def resolve(name_or_path: str) -> Config:
    p = Path(name_or_path)
    if p.suffix == ".toml" and p.exists():
        return load(p)
    sc = builtin_scenarios()
    if name_or_path in sc:
        return load(sc[name_or_path])
    raise ConfigError(f"scenario '{name_or_path}' not found (built-in: {', '.join(sc)})")


def dump_toml(cfg: Config) -> str:
    lines = []
    for sec, data in cfg.to_dict().items():
        lines.append(f"[{sec}]")
        for k, v in data.items():
            if isinstance(v, bool):
                s = "true" if v else "false"
            elif isinstance(v, str):
                s = '"' + v.replace('"', '\\"') + '"'
            else:
                s = repr(v)
            lines.append(f"{k} = {s}")
        lines.append("")
    return "\n".join(lines)
