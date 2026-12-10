#!/usr/bin/env python3
"""Split a large Rust file into child modules that share the parent's imports.

  split_module.py FILE SPEC [SPEC ...]

Each SPEC is  child|doc|A:B[,A:B...][|impl Type]
  A:B   the items from the one starting at line A to the end of the one
        starting at line B (1-based, in the file as given). Doc comments and
        attributes above A are taken along; the end of B is found by matching
        braces.
  impl  the ranges are methods of `impl Type` and are wrapped in a new
        `impl Type` block in the child.

Private items are widened to pub(super) so the parent and its other children
keep calling them; moved top-level items are re-exported from the parent with a
glob, so paths elsewhere in the crate do not change.
"""
import os, re, sys

path, *specs = sys.argv[1:]
lines = open(path).read().split('\n')


def item_end(start):
    """Index (0-based) of the last line of the item starting at index start."""
    depth, seen = 0, False
    for i in range(start, len(lines)):
        code = re.sub(r'"(\\.|[^"\\])*"', '""', lines[i])
        code = re.sub(r"'(\\.|[^'\\])'", "''", code)
        code = code.split('//')[0]
        for ch in code:
            if ch in '{([':
                depth += 1; seen = True
            elif ch in '})]':
                depth -= 1
        if seen and depth == 0 and (code.rstrip().endswith(('}', ';', '),', '},')) or code.rstrip() == ''):
            return i
        if not seen and code.rstrip().endswith(';'):
            return i
    raise SystemExit(f'no end for item at line {start + 1}')


def item_start(a):
    i = a - 1
    while i > 0 and re.match(r'^\s*(///|#\[|//)', lines[i - 1]):
        i -= 1
    return i


taken = set()
children = []
for spec in specs:
    parts = spec.split('|')
    child, doc, rng = parts[0], parts[1], parts[2]
    impl = parts[3][5:] if len(parts) > 3 and parts[3].startswith('impl ') else None
    chunks = []
    for r in rng.split(','):
        a, b = map(int, r.split(':'))
        s, e = item_start(a), item_end(b - 1)
        assert not (set(range(s, e + 1)) & taken), f'overlap in {r}'
        taken.update(range(s, e + 1))
        chunks.append('\n'.join(lines[s:e + 1]))
    children.append((child, doc, impl, '\n\n'.join(chunks)))

d = os.path.dirname(os.path.abspath(path))
stem = os.path.basename(path)[:-3]
cdir = d if stem in ('mod', 'main', 'lib') else os.path.join(d, stem)
os.makedirs(cdir, exist_ok=True)
decls = []
for child, doc, impl, body in children:
    if impl:
        body = re.sub(r'(?m)^(    )((?:#\[[^\n]*\]\n    )*)(fn |const )', r'\1\2pub(super) \3', body)
        body = 'impl ' + impl + ' {\n' + body + '\n}'
    else:
        body = re.sub(r'(?m)^((?:#\[[^\n]*\]\n)*)(fn |const |static |struct |enum |type )', r'\1pub(super) \2', body)
        out, inherent, in_struct = [], False, False
        for l in body.split('\n'):
            if re.match(r'^impl\b', l):
                inherent = ' for ' not in l
            elif re.match(r'^\S', l) and not l.startswith(('}', '//', '#')):
                inherent = False
            if inherent:
                l = re.sub(r'^(    )(fn |const )', r'\1pub(super) \2', l)
            if re.match(r'^(pub(\([a-z]+\))? )?struct \w+.*\{$', l):
                in_struct = True
            elif l.startswith('}'):
                in_struct = False
            elif in_struct:
                l = re.sub(r'^(    )([a-z_][a-z0-9_]*: )', r'\1pub(super) \2', l)
            out.append(l)
        body = '\n'.join(out)
    # the child sits one level deeper: relative paths gain a level
    body = re.sub(r'\bsuper::', 'super::super::', body)
    cpath = os.path.join(cdir, child + '.rs')
    assert not os.path.exists(cpath), cpath
    head = f'//! {doc}\n//!\n//! Split out of the parent module, whose imports it shares.\n\n#[allow(clippy::wildcard_imports)]\nuse super::*;\n\n'
    open(cpath, 'w').write(head + body + '\n')
    decls.append(f'mod {child};')
    if not impl:
        decls.append(f'#[allow(unused_imports)]\npub use {child}::*;')
    print(f'{path}: {child}.rs  {body.count(chr(10)) + 1} lines')

rest = [l for i, l in enumerate(lines) if i not in taken]
pos = 0
for i, l in enumerate(rest):
    if re.match(r'^(pub(\(crate\))? )?(mod|use) ', l):
        pos = i + 1
    if re.match(r'^(pub |pub\(crate\) |pub\(super\) )?(fn|struct|enum|impl|const|static|trait|type) ', l) or l.startswith('#['):
        break
# a multi-line `use` ends at its closing brace
while pos < len(rest) and pos > 0 and not rest[pos - 1].rstrip().endswith(';'):
    pos += 1
rest[pos:pos] = decls
out = re.sub(r'\n{3,}', '\n\n', '\n'.join(rest))
open(path, 'w').write(out)
