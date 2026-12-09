import pytest

from toksim.config import resolve
from toksim.engine import FAULTS, Engine
from toksim.plant.magnets import TF_AT_FIELD


def _run(cfg, seed=3, t_max=400.0, until=None):
    eng = Engine(cfg, seed=seed, archive=False)
    eng.cmd_tf_energise()
    started = False
    while eng.t < t_max:
        eng.step()
        if eng.mag.tf_state == TF_AT_FIELD and eng.phase == "IDLE" and not started:
            assert eng.cmd_start_pulse()
            started = True
        if until is not None and until(eng):
            break
        if started and eng.pulses:
            break
    return eng


def test_compact_pulse_completes_with_burning_plasma():
    cfg = resolve("compact-hts")
    cfg.pulse.flattop = 8.0
    eng = _run(cfg)
    assert len(eng.pulses) == 1
    p = eng.pulses[0]
    assert "disruption" not in p["reason"]
    assert p["max_pfus"] > 50.0
    assert p["h_mode_time"] > 1.0
    assert p["max_q"] > 1.0


def test_precheck_blocks_without_field():
    eng = Engine(resolve("compact-hts"), seed=1, archive=False)
    assert eng.cmd_start_pulse() is False
    assert any("TF coils" in name and not ok for name, ok in eng.precheck())


def test_vs_fault_causes_vde_disruption():
    cfg = resolve("compact-hts")
    cfg.pulse.flattop = 30.0
    eng = _run(cfg, until=lambda e: e.phase == "FLAT-TOP" and e.phase_t > 1.0)
    assert eng.phase == "FLAT-TOP"
    eng.cmd_inject_fault("vs_ps")
    eng.advance(5.0)
    assert eng.plasma.disrupt is not None or not eng.plasma.alive
    assert eng.health.disruptions >= 1 or eng.plasma.disrupt is not None


@pytest.mark.parametrize("fault", sorted(FAULTS))
def test_faults_inject_and_clear(fault):
    eng = Engine(resolve("compact-hts"), seed=1, archive=False)
    eng.advance(1.0)
    assert eng.cmd_inject_fault(fault)
    eng.advance(0.5)
    eng.cmd_clear_faults()
    assert not eng.faults


def test_snapshot_roundtrip(tmp_path):
    eng = Engine(resolve("compact-hts"), seed=2, archive=False)
    eng.cmd_tf_energise()
    eng.advance(5.0)
    p = tmp_path / "s.tsim"
    eng.save_state(p)
    eng2 = Engine.load_state(p)
    eng.advance(1.0)
    eng2.advance(1.0)
    assert eng2.t == pytest.approx(eng.t)
    assert eng2.mag.b0 == pytest.approx(eng.mag.b0)


def test_csv_export(tmp_path):
    eng = Engine(resolve("compact-hts"), seed=2, archive=False)
    eng.advance(2.0)
    p = tmp_path / "t.csv"
    eng.export_csv(p)
    lines = p.read_text().splitlines()
    assert lines[0].startswith("time_s,ip,")
    assert len(lines) > 10
