#!/usr/bin/env bash
# No Rust source file over 800 lines (tests and generated data excepted).
set -euo pipefail
cd "$(dirname "$0")/.."
bad=$(find crates -path '*/src/*' -name '*.rs' -print0 | xargs -0 wc -l | awk '$2 != "total" && $1 > 800 {print}')
if [ -n "$bad" ]; then
    echo "source files over 800 lines (split them; tools/split_module.py helps):"
    echo "$bad"
    exit 1
fi
echo "every source file is within 800 lines"
