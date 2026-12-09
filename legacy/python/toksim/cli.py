"""Command-line entry point.

  toksim                       start the operator console (GUI)
  toksim gui [SCENARIO]        same, with a scenario preselected
  toksim run SCENARIO [...]    headless batch pulse(s) with CSV export
  toksim list                  list built-in scenarios
  toksim show SCENARIO         print the fully resolved configuration as TOML
"""
from __future__ import annotations

import argparse
import sys
import time

from . import __version__
from .config import ConfigError, builtin_scenarios, dump_toml, resolve


def _cmd_list(_args):
    for name, path in builtin_scenarios().items():
        from .config import load
        cfg = load(path)
        m = cfg.machine
        print(f"{name:20s} {m.name:36s} R0={m.R0:4.2f} a={m.a:4.2f} B0={m.b0:5.2f} T  Ip={cfg.pulse.ip_flattop:5.2f} MA")
    return 0


def _cmd_show(args):
    print(dump_toml(resolve(args.scenario)))
    return 0


def _fmt_status(eng):
    v = eng.v
    return (f"t={eng.t:9.2f}s  {eng.phase:<20s} Ip={v['ip']:6.2f}MA  ne={v['nbar']:5.2f}  "
            f"Te0={v['te0']:5.1f}keV  W={v['w_th']:6.0f}MJ  Pfus={v['p_fus']:7.1f}MW  Q={v['q_plasma']:5.2f}  "
            f"{v['mode']}  bN={v['beta_n']:4.2f}  qdiv={v['q_div']:5.1f}  Pnet={v['p_net']:7.1f}MW")


def _cmd_run(args):
    from .engine import IDLE, Engine
    from .plant.magnets import TF_AT_FIELD

    cfg = resolve(args.scenario)
    if args.flattop is not None:
        cfg.pulse.flattop = args.flattop
    if args.tritium is not None:
        cfg.pulse.tritium_frac = args.tritium
    eng = Engine(cfg, seed=args.seed, archive=not args.no_archive)
    eng.auto_cycle = args.pulses > 1
    eng.cmd_tf_energise()
    t_wall = time.perf_counter()
    last_print = -1e9
    n_log = 0
    started = False
    while eng.t < args.max_time:
        eng.step()
        if eng.mag.tf_state == TF_AT_FIELD and eng.phase == IDLE and not started:
            eng.cmd_start_pulse()
            started = True
        if not args.quiet:
            while n_log < len(eng.log.entries):
                e = eng.log.entries[n_log]
                n_log += 1
                print(f"{e.t:10.2f}  {e.severity:5s}  {e.source:11s} {e.text}")
            if eng.t - last_print >= args.interval:
                last_print = eng.t
                print("   " + _fmt_status(eng))
        if len(eng.pulses) >= args.pulses and eng.phase in ("IDLE", "DWELL / CS RECHARGE", "POST-DISRUPTION"):
            break
    wall = time.perf_counter() - t_wall
    if args.csv:
        eng.export_csv(args.csv)
        print(f"trend data written to {args.csv}")
    print()
    print(f"{'pulse':>5} {'dur[s]':>8} {'flat[s]':>8} {'Ip[MA]':>7} {'Pfus[MW]':>9} {'Q':>6} {'W[MJ]':>7} "
          f"{'Efus[GJ]':>9} {'ELMs':>6}  termination")
    for p in eng.pulses:
        print(f"{p['pulse']:5d} {p['duration']:8.1f} {p['t_flattop']:8.1f} {p['max_ip']:7.2f} {p['max_pfus']:9.1f} "
              f"{p['max_q']:6.2f} {p['max_w']:7.0f} {p['e_fus']:9.2f} {p['elms']:6d}  {p['reason']}")
    print(f"\nsimulated {eng.t:.1f} s in {wall:.1f} s wall-clock ({eng.t / max(wall, 1e-9):.1f}x real time)")
    return 0


def _cmd_gui(args):
    try:
        from .ui.app import main as gui_main
    except ImportError as exc:  # pragma: no cover
        print(f"toksim: GUI unavailable ({exc}). Is PySide6 installed?", file=sys.stderr)
        return 2
    return gui_main(getattr(args, "scenario", None))


def main(argv=None):
    ap = argparse.ArgumentParser(prog="toksim", description="TOKSIM integrated tokamak plant simulator")
    ap.add_argument("--version", action="version", version=f"toksim {__version__}")
    sub = ap.add_subparsers(dest="cmd")
    g = sub.add_parser("gui", help="start the operator console")
    g.add_argument("scenario", nargs="?")
    sub.add_parser("list", help="list built-in scenarios")
    s = sub.add_parser("show", help="print resolved scenario configuration")
    s.add_argument("scenario")
    r = sub.add_parser("run", help="run pulses headless")
    r.add_argument("scenario", help="built-in scenario name or path to a .toml file")
    r.add_argument("--pulses", type=int, default=1)
    r.add_argument("--flattop", type=float, help="override flat-top duration [s]")
    r.add_argument("--tritium", type=float, help="override tritium fraction")
    r.add_argument("--max-time", type=float, default=1.0e5, help="simulated time limit [s]")
    r.add_argument("--interval", type=float, default=10.0, help="status print interval [s]")
    r.add_argument("--csv", help="write trend data to CSV")
    r.add_argument("--seed", type=int, default=1)
    r.add_argument("--quiet", action="store_true")
    r.add_argument("--no-archive", action="store_true", help="do not write the pulse archive")
    args = ap.parse_args(argv)
    try:
        if args.cmd is None:
            return _cmd_gui(args)
        return {"gui": _cmd_gui, "list": _cmd_list, "show": _cmd_show, "run": _cmd_run}[args.cmd](args)
    except ConfigError as exc:
        print(f"toksim: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
