# TOKSIM 1.x (Python / Qt), legacy

This is the original Python implementation of TOKSIM, kept for reference and
for comparison runs. It is superseded by TOKSIM 2 (Rust, in the repository
root), whose simulation core reproduces this model's flat-top results and
adds the balance-of-plant, safety and accident models.

```bash
nix run .#toksim-python                      # from the repository root
nix develop .#python                         # numpy, PySide6, pytest
cd legacy/python && python -m toksim run large-sc-tokamak
cd legacy/python && pytest
```

Commands: `toksim [gui] [SCENARIO]`, `toksim run SCENARIO`, `toksim list`,
`toksim show SCENARIO`.

Note: the `compact-hts` scenario in TOKSIM 2 uses `divertor_spread = 110`
(strike-point sweeping); this version keeps the original 60.
