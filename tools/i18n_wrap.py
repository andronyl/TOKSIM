#!/usr/bin/env python3
"""Wrap user-visible text in the workstation sources with the translation
macros: string literals become t!("..."), format!(...) becomes tf!(...) and
enum .label() / .title() calls become t!(...), in the arguments of egui's
text-taking calls. Idempotent. Usage: i18n_wrap.py FILE..."""
import re
import sys

# call name -> argument indices holding text
METHODS = {
    'label': [0], 'button': [0], 'small_button': [0], 'heading': [0], 'on_hover_text': [0],
    'hint_text': [0], 'link': [0], 'collapsing': [0], 'selectable_label': [1], 'checkbox': [1],
    'radio_value': [2], 'selectable_value': [2], 'on_disabled_hover_text': [0], 'monospace': [0],
    'small': [0], 'strong': [0], 'weak': [0], 'selected_text': [0],
}
CTORS = {'RichText::new': [0], 'Window::new': [0], 'Button::new': [0], 'CollapsingHeader::new': [0], 'Checkbox::new': [1]}
ENUM_CALL = re.compile(r'^&?[A-Za-z_][\w\.\[\]]*(\(\)[\w\.]*)*\.(label|title|description|describe)\(\)$')
# struct fields that hold prose from the simulation core
FIELD = re.compile(r'^&?[A-Za-z_][\w\.\[\]]*\.(text|title|brief|hint|cause|consequence|response|requirement|description|instrument|why|reply)$')


def split_args(s, i):
    """s[i] is '('. Return (list of (start, end) of each argument, index of ')')."""
    depth = 0
    args = []
    start = i + 1
    j = i
    n = len(s)
    while j < n:
        c = s[j]
        if c == '"':
            j += 1
            while j < n and s[j] != '"':
                if s[j] == '\\':
                    j += 1
                j += 1
        elif c == "'" and j + 2 < n and (s[j + 2] == "'" or (s[j + 1] == '\\' and s[j + 3] == "'")):
            j += 2 if s[j + 2] == "'" else 3
        elif c == 'r' and s.startswith('r#"', j):
            k = s.index('"#', j + 3)
            j = k + 1
        elif c in '([{':
            depth += 1
        elif c in ')]}':
            depth -= 1
            if depth == 0:
                args.append((start, j))
                return args, j
        elif c == ',' and depth == 1:
            args.append((start, j))
            start = j + 1
        j += 1
    return args, None


def wrap_arg(a):
    t = a.strip()
    if not t:
        return None
    if re.fullmatch(r'"(?:[^"\\]|\\.)*"', t):
        body = t[1:-1]
        if re.search(r'[A-Za-z]', body) and not re.fullmatch(r'[\w\-]{0,2}', body):
            return 't!(' + t + ')'
        return None
    if t.startswith('format!(') and t.endswith(')'):
        return 'tf!(' + t[len('format!('):]
    if t.startswith('&format!(') and t.endswith(')'):
        return '&tf!(' + t[len('&format!('):]
    if ENUM_CALL.match(t) or FIELD.match(t):
        return 't!(' + t.lstrip('&') + ')'
    # loop variables over arrays of labels
    if re.fullmatch(r'\*?(h|t|txt|lab|g|n|name|title|head|hdr|label)', t):
        return 't!(' + t.lstrip('*') + ')'
    return None


def process(src):
    out = src
    pat = re.compile(r'(\.(%s|text)|\b(%s|tf!))\(' % ('|'.join(METHODS), '|'.join(re.escape(k) for k in CTORS)))
    pos = 0
    changed = 0
    while True:
        m = pat.search(out, pos)
        if not m:
            break
        name = m.group(2) or m.group(3)
        # skip macro definitions and already-translated contexts
        paren = m.end() - 1
        args, close = split_args(out, paren)
        if close is None:
            pos = m.end()
            continue
        if name == 'text':
            # painter.text(pos, align, text, font, colour): five arguments
            idxs = [2] if len(args) == 5 else []
        elif name == 'tf!':
            idxs = list(range(1, len(args)))
        else:
            idxs = METHODS.get(name) or CTORS.get(name, [])
        reps = []
        for k in idxs:
            if k < len(args):
                a0, a1 = args[k]
                w = wrap_arg(out[a0:a1])
                if name == 'tf!' and w and not (FIELD.match(out[a0:a1].strip()) or ENUM_CALL.match(out[a0:a1].strip())):
                    w = None
                if w:
                    lead = len(out[a0:a1]) - len(out[a0:a1].lstrip())
                    trail = len(out[a0:a1]) - len(out[a0:a1].rstrip())
                    reps.append((a0 + lead, a1 - trail, w))
        for a0, a1, w in sorted(reps, reverse=True):
            out = out[:a0] + w + out[a1:]
            changed += 1
        pos = m.end()
    return out, changed


for f in sys.argv[1:]:
    s = open(f, encoding='utf-8').read()
    o, n = process(s)
    if n:
        if 'use crate::i18n::' not in o and 'crate::i18n::{t' not in o:
            # add the import after the last top-level `use` line
            lines = o.split('\n')
            last = max(i for i, l in enumerate(lines) if l.startswith('use '))
            # find end of that use statement
            while not lines[last].rstrip().endswith(';'):
                last += 1
            lines.insert(last + 1, '#[allow(unused_imports)]\nuse crate::i18n::{t, tf};')
            o = '\n'.join(lines)
        open(f, 'w', encoding='utf-8').write(o)
    print(f, n)
