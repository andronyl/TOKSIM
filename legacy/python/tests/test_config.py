import pytest

from toksim.config import ConfigError, builtin_scenarios, dump_toml, from_dict, load, resolve


def test_builtin_scenarios_load():
    names = builtin_scenarios()
    assert {"large-sc-tokamak", "compact-hts", "demo-class", "pilot-plant-hts"} <= set(names)
    for path in names.values():
        cfg = load(path)
        assert cfg.machine.R0 > cfg.machine.a > 0


def test_unknown_key_rejected():
    with pytest.raises(ConfigError):
        from_dict({"machine": {"R0": 6.2, "major_radius_typo": 1.0}})


def test_wrong_type_rejected():
    with pytest.raises(ConfigError):
        from_dict({"machine": {"R0": "six"}})


def test_dump_roundtrip(tmp_path):
    cfg = resolve("compact-hts")
    p = tmp_path / "x.toml"
    p.write_text(dump_toml(cfg))
    cfg2 = load(p)
    assert cfg2.to_dict() == cfg.to_dict()
