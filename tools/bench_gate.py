#!/usr/bin/env python3
"""Fail when a benchmark got slower than allowed against a criterion baseline.

Usage (what CI does):
    git checkout <base> && cargo bench -- --save-baseline base
    git checkout <head> && cargo bench -- --baseline base
    tools/bench_gate.py [--limit 0.10] [target/criterion]

Reads each benchmark's change/estimates.json (relative change of the mean)
and fails if any slowed by more than the limit, with the confidence interval
entirely above zero so that noise alone does not fail the build.
"""
import json
import pathlib
import sys

args = sys.argv[1:]
limit = 0.10
if '--limit' in args:
    i = args.index('--limit')
    limit = float(args[i + 1])
    del args[i:i + 2]
root = pathlib.Path(args[0] if args else 'target/criterion')
rows, failed = [], []
for est in sorted(root.glob('**/change/estimates.json')):
    name = str(est.parent.parent.relative_to(root))
    m = json.loads(est.read_text())['mean']
    change, lo = m['point_estimate'], m['confidence_interval']['lower_bound']
    rows.append((name, change))
    if change > limit and lo > 0:
        failed.append(name)
for name, change in rows:
    flag = '  SLOWER' if name in failed else ''
    print(f'{change * 100:+7.1f} %  {name}{flag}')
if not rows:
    print('no criterion comparisons found under', root)
    sys.exit(1)
if failed:
    print(f'\n{len(failed)} benchmark(s) slower by more than {limit * 100:.0f} %')
    sys.exit(1)
print(f'\nall {len(rows)} benchmarks within {limit * 100:.0f} % of the baseline')
