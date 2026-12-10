#!/usr/bin/env python3
"""The user manual has one source, docs/manual/manual.md, holding every section
in English and Japanese side by side. This tool writes README.md (English) and
README.ja.md (Japanese) from it.

    tools/manual.py            write README.md and README.ja.md
    tools/manual.py --check    fail if they are not what the source gives (CI)
    tools/manual.py --split    (once) build the source from the two READMEs

In the source each section is
    <!-- section -->
    <!-- en -->
    ...English...
    <!-- ja -->
    ...Japanese...
The two languages must have the same sections, in the same order, so the
manual viewer can switch language without losing the reader's place.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / 'docs/manual/manual.md'
OUT = {'en': ROOT / 'README.md', 'ja': ROOT / 'README.ja.md'}
HEAD = ('<!-- TOKSIM user manual: the one source of README.md and README.ja.md.\n'
        '     Edit both languages of a section together, then run tools/manual.py. -->\n')


def sections(text):
    """Split at level-1 and level-2 headings outside code fences."""
    out, cur, fence = [], [], False
    for line in text.splitlines(keepends=True):
        if line.startswith('```'):
            fence = not fence
        if not fence and re.match(r'^##? ', line) and cur:
            out.append(''.join(cur))
            cur = []
        cur.append(line)
    out.append(''.join(cur))
    return out


def split():
    en, ja = (sections(OUT[k].read_text(encoding='utf-8')) for k in ('en', 'ja'))
    if len(en) != len(ja):
        sys.exit(f'README.md has {len(en)} sections, README.ja.md {len(ja)}')
    body = ''.join(f'<!-- section -->\n<!-- en -->\n{e}<!-- ja -->\n{j}' for e, j in zip(en, ja))
    SRC.parent.mkdir(parents=True, exist_ok=True)
    SRC.write_text(HEAD + body, encoding='utf-8')


def build():
    text = SRC.read_text(encoding='utf-8')
    if not text.startswith(HEAD):
        sys.exit(f'{SRC}: missing header')
    parts = text[len(HEAD):].split('<!-- section -->\n')[1:]
    out = {'en': [], 'ja': []}
    for i, p in enumerate(parts, 1):
        m = re.fullmatch(r'<!-- en -->\n(.*?)<!-- ja -->\n(.*)', p, re.S)
        if not m:
            sys.exit(f'{SRC}: section {i} needs an <!-- en --> part and an <!-- ja --> part')
        for lang, chunk in (('en', m.group(1)), ('ja', m.group(2))):
            if not re.match(r'^##? ', chunk) and i > 1:
                sys.exit(f'{SRC}: section {i} ({lang}) must start with a # or ## heading')
            out[lang].append(chunk)
    return {k: ''.join(v) for k, v in out.items()}


if __name__ == '__main__':
    if '--split' in sys.argv:
        split()
    texts = build()
    if '--check' in sys.argv:
        stale = [str(OUT[k].relative_to(ROOT)) for k, t in texts.items() if OUT[k].read_text(encoding='utf-8') != t]
        if stale:
            sys.exit(f'out of date with docs/manual/manual.md: {", ".join(stale)} (run tools/manual.py)')
        print('README.md and README.ja.md match docs/manual/manual.md')
    else:
        for k, t in texts.items():
            OUT[k].write_text(t, encoding='utf-8')
