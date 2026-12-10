#!/usr/bin/env python3
"""Build crates/toksim/assets/map/japan.txt from Natural Earth (public domain).

Input: ne_10m_admin_1_states_provinces.shp (https://www.naturalearthdata.com/)
Output: one line per prefecture ring: R<TAB>name<TAB>name_ja<TAB>lon,lat lon,lat ...
Rings are simplified (Douglas-Peucker, 0.008 deg) and rings smaller than
0.0004 deg2 are dropped.
Usage: build_japan_map.py <shapefile> <output>
"""
import sys
import shapefile


def dp(pts, eps):
    if len(pts) < 3:
        return pts
    (x1, y1), (x2, y2) = pts[0], pts[-1]
    dx, dy = x2 - x1, y2 - y1
    L = (dx * dx + dy * dy) ** 0.5 or 1e-12
    dmax, idx = 0.0, 0
    for i in range(1, len(pts) - 1):
        x, y = pts[i]
        d = abs(dy * x - dx * y + x2 * y1 - y2 * x1) / L
        if d > dmax:
            dmax, idx = d, i
    if dmax > eps:
        return dp(pts[:idx + 1], eps)[:-1] + dp(pts[idx:], eps)
    return [pts[0], pts[-1]]


def ring(pts, eps):
    h = len(pts) // 2
    out = dp(pts[:h + 1], eps)[:-1] + dp(pts[h:], eps)
    return out


def area(p):
    return abs(sum(p[i][0] * p[i - 1][1] - p[i - 1][0] * p[i][1] for i in range(len(p)))) / 2


r = shapefile.Reader(sys.argv[1])
f = [x[0] for x in r.fields[1:]]
lines = ["# Japan prefectures, Natural Earth 1:10m admin-1 (public domain), simplified"]
for sr in r.iterShapeRecords():
    rec = dict(zip(f, sr.record))
    if rec['adm0_a3'] != 'JPN':
        continue
    s = sr.shape
    parts = list(s.parts) + [len(s.points)]
    for a, b in zip(parts[:-1], parts[1:]):
        pts = s.points[a:b]
        if area(pts) < 0.0004:
            continue
        pts = ring(pts, 0.008)
        if len(pts) < 4:
            continue
        lines.append('R\t%s\t%s\t%s' % (rec['name'], rec['name_ja'], ' '.join('%.3f,%.3f' % (x, y) for x, y in pts)))
open(sys.argv[2], 'w', encoding='utf-8').write('\n'.join(lines) + '\n')
print(len(lines) - 1, 'rings')
