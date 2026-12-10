#!/usr/bin/env python3
"""Build TOKSIM's Sado Island geography from OpenStreetMap and terrain tiles.

Inputs (fetched separately, see the README "Map data" section):
  sado.json    Overpass export: coastline, trunk..tertiary roads, ferry routes, named water
  places.json  Overpass export: places, town offices, ports, hospitals, peaks
  tiles/       Terrarium elevation tiles (zoom 12) covering the island
Outputs:
  sado.geo     text: places, coastline, road graph, ferries, lakes (metres, local grid)
  sado.dem     binary: 'SDEM', nx, ny (u32), x0, y0, cell (f32, metres), i16 heights

Map data (c) OpenStreetMap contributors, ODbL. Terrain: Mapzen/AWS terrain tiles.
"""
import json, math, struct, sys, os
from PIL import Image

LAT0, LON0 = 38.05, 138.38
KX = 111320.0 * math.cos(math.radians(LAT0))
KY = 110950.0

def xy(lat, lon):
    return ((lon - LON0) * KX, (lat - LAT0) * KY)

def dp(pts, tol):
    if len(pts) < 3:
        return pts
    if pts[0] == pts[-1] and len(pts) > 4:
        h = len(pts) // 2
        return dp(pts[:h + 1], tol)[:-1] + dp(pts[h:], tol)
    keep = [False] * len(pts)
    keep[0] = keep[-1] = True
    stack = [(0, len(pts) - 1)]
    while stack:
        a, b = stack.pop()
        ax, ay = pts[a]; bx, by = pts[b]
        dx, dy = bx - ax, by - ay
        L = math.hypot(dx, dy) or 1e-9
        best, bi = -1, -1
        for i in range(a + 1, b):
            px, py = pts[i]
            d = abs(dy * (px - ax) - dx * (py - ay)) / L
            if d > best:
                best, bi = d, i
        if best > tol:
            keep[bi] = True
            stack += [(a, bi), (bi, b)]
    return [p for p, k in zip(pts, keep) if k]

src = sys.argv[1] if len(sys.argv) > 1 else '.'
out = sys.argv[2] if len(sys.argv) > 2 else '.'
d = json.load(open(os.path.join(src, 'sado.json')))
nodes = {e['id']: (e['lat'], e['lon']) for e in d['elements'] if e['type'] == 'node'}
ways = [e for e in d['elements'] if e['type'] == 'way']
lines = ['# TOKSIM Sado geography. Map data (c) OpenStreetMap contributors, ODbL 1.0.',
         f'# local grid: metres east/north of {LAT0}N {LON0}E']

# --- places
P = [
 ('Ryotsu', '両津', 'town', 38.0790, 138.4330, 14000),
 ('Sawata', '佐和田', 'town', 37.9983, 138.3219, 9000),
 ('Kanai', '金井', 'town', 38.0183, 138.3682, 7000),
 ('Aikawa', '相川', 'town', 38.0330, 138.2420, 7000),
 ('Ogi', '小木', 'town', 37.8160, 138.2740, 3000),
 ('Mano', '真野', 'town', 37.9600, 138.3460, 5000),
 ('Hatano', '畑野', 'town', 37.9880, 138.3950, 4500),
 ('Niibo', '新穂', 'town', 38.0140, 138.4220, 4000),
 ('Hamochi', '羽茂', 'village', 37.8500, 138.3150, 3000),
 ('Akadomari', '赤泊', 'village', 37.8700, 138.4050, 2000),
 ('Matsugasaki', '松ケ崎', 'village', 37.9180, 138.4880, 800),
 ('Nishimikawa', '西三川', 'village', 37.9054, 138.2954, 600),
 ('Sawane', '沢根', 'village', 38.0060, 138.2780, 2000),
 ('Futami', '二見', 'village', 37.9767, 138.2557, 600),
 ('Shukunegi', '宿根木', 'village', 37.8091, 138.2439, 300),
 ('Tassha', '達者', 'village', 38.0784, 138.2497, 300),
 ('Takachi', '高千', 'village', 38.1952, 138.3322, 800),
 ('Iwayaguchi', '岩谷口', 'village', 38.2586, 138.4371, 200),
 ('Washizaki', '鷲崎', 'village', 38.3224, 138.5138, 400),
 ('Kitakoura', '北小浦', 'village', 38.2790, 138.5072, 300),
 ('Suizu', '水津', 'village', 38.0736, 138.5675, 300),
 ('Katanoo', '片野尾', 'village', 38.0536, 138.5654, 300),
 ('Ota', '多田', 'village', 37.9124, 138.4792, 300),
 ('Ryotsu port', '両津港', 'port', 38.0817, 138.4381, 0),
 ('Ogi port', '小木港', 'port', 37.8163, 138.2822, 0),
 ('Akadomari port', '赤泊港', 'port', 37.8690, 138.4110, 0),
 ('Sado airport', '佐渡空港', 'airport', 38.0611, 138.4141, 0),
 ('Regional hospital (Sawata)', '地域中核病院（佐和田）', 'hospital', 38.0198, 138.3662, 0),
 ('Ryotsu hospital', '両津病院', 'hospital', 38.0888, 138.4306, 0),
 ('Island fire HQ (Kanai)', '島消防本部（金井）', 'fire', 38.0150, 138.3700, 0),
 ('Fire station (Ryotsu)', '両津消防署', 'fire', 38.0840, 138.4300, 0),
 ('Fire station (Ogi)', '小木消防出張所', 'fire', 37.8200, 138.2760, 0),
 ('Fire station (Aikawa)', '相川消防署', 'fire', 38.0300, 138.2450, 0),
 ('Island police HQ (Kanai)', '島警察本部（金井）', 'police', 37.9747, 138.3595, 0),
 ('Police box (Ryotsu)', '両津交番', 'police', 38.0818, 138.4361, 0),
 ('City office (Kanai)', '市役所（金井）', 'office', 38.0183, 138.3682, 0),
 ('Ryotsu town office', '両津支所', 'office', 38.0805, 138.4350, 0),
 ('Aikawa town office', '相川支所', 'office', 38.0327, 138.2394, 0),
 ('Sawata town office', '佐和田支所', 'office', 37.9983, 138.3219, 0),
 ('Ogi town office', '小木支所', 'office', 37.8193, 138.2740, 0),
 ('Prefectural island office (Aikawa)', '県地域振興局（相川）', 'office', 38.0305, 138.2406, 0),
]
pl = json.load(open(os.path.join(src, 'places.json')))
for e in pl['elements']:
    t = e.get('tags', {})
    if t.get('natural') == 'peak' and t.get('ele'):
        try:
            ele = float(t['ele'])
        except ValueError:
            continue
        if ele >= 600:
            P.append((t.get('name:en') or t.get('name:ja-Latn') or '', t['name'], 'peak', e['lat'], e['lon'], int(ele)))
for en, ja, kind, lat, lon, n in P:
    x, y = xy(lat, lon)
    lines.append(f'P\t{kind}\t{x:.0f}\t{y:.0f}\t{n}\t{en}\t{ja}')

# --- coastline: stitch ways into rings
coast = [w for w in ways if w.get('tags', {}).get('natural') == 'coastline']
segs = [[n for n in w['nodes'] if n in nodes] for w in coast]
by_start = {}
for s in segs:
    by_start.setdefault(s[0], []).append(s)
used = set(); rings = []
for s in segs:
    if id(s) in used:
        continue
    used.add(id(s)); ring = list(s)
    while ring[-1] != ring[0]:
        nxt = [c for c in by_start.get(ring[-1], []) if id(c) not in used]
        if not nxt:
            break
        used.add(id(nxt[0])); ring += nxt[0][1:]
    rings.append(ring)
nc = 0
for r in rings:
    pts = [xy(*nodes[n]) for n in r]
    per = sum(math.hypot(pts[i+1][0]-pts[i][0], pts[i+1][1]-pts[i][1]) for i in range(len(pts)-1))
    if per < 400:
        continue
    pts = dp(pts, 25.0 if per > 20000 else 15.0)
    nc += len(pts)
    lines.append('C\t' + ' '.join(f'{x:.0f},{y:.0f}' for x, y in pts))
print('coast rings', len(rings), 'points', nc)

# --- roads: graph with junction nodes kept
CLS = {'trunk': 0, 'primary': 1, 'secondary': 2, 'tertiary': 3}
roads = [w for w in ways if w.get('tags', {}).get('highway') in CLS]
use = {}
for w in roads:
    for i, n in enumerate(w['nodes']):
        use[n] = use.get(n, 0) + (2 if i in (0, len(w['nodes']) - 1) else 1)
idx = {}; npts = []
def nid(n):
    if n not in idx:
        idx[n] = len(npts); npts.append(xy(*nodes[n]))
    return idx[n]
edges = []
for w in roads:
    t = w['tags']; c = CLS[t['highway']]
    ref = t.get('ref', '').replace(';', '/').replace(' ', '')
    name = t.get('name', '').replace('\t', ' ')
    ns = [n for n in w['nodes'] if n in nodes]
    cut = [0] + [i for i in range(1, len(ns) - 1) if use[ns[i]] > 1] + [len(ns) - 1]
    for a, b in zip(cut, cut[1:]):
        seg = ns[a:b + 1]
        pts = dp([xy(*nodes[n]) for n in seg], 20.0)
        shape = pts[1:-1]
        ia, ib = nid(seg[0]), nid(seg[-1])
        if ia == ib and not shape:
            continue
        edges.append((ia, ib, c, ref, name, shape))
lines.append(f'# road graph: {len(npts)} junctions, {len(edges)} edges')
for i, (x, y) in enumerate(npts):
    lines.append(f'N\t{x:.0f}\t{y:.0f}')
for a, b, c, ref, name, shape in edges:
    lines.append(f'E\t{a}\t{b}\t{c}\t{ref or "-"}\t{" ".join(f"{x:.0f},{y:.0f}" for x, y in shape) or "-"}\t{name}')
print('road nodes', len(npts), 'edges', len(edges), 'shape pts', sum(len(e[5]) for e in edges))

# --- ferries and lakes
for w in ways:
    t = w.get('tags', {})
    if t.get('route') == 'ferry':
        # only the two island crossings, under generic route names (no operator branding)
        nm = t.get('name', '')
        if '両津' in nm:
            nm = 'Niigata-Ryotsu|新潟－両津航路'
        elif '小木' in nm:
            nm = 'Naoetsu-Ogi|直江津－小木航路'
        else:
            continue
        pts = dp([xy(*nodes[n]) for n in w['nodes'] if n in nodes], 60.0)
        lines.append(f'F\t{nm}\t' + ' '.join(f'{x:.0f},{y:.0f}' for x, y in pts))
    if t.get('natural') == 'water' and t.get('name'):
        pts = dp([xy(*nodes[n]) for n in w['nodes'] if n in nodes], 15.0)
        if len(pts) > 3:
            lines.append(f'W\t{t["name"]}\t' + ' '.join(f'{x:.0f},{y:.0f}' for x, y in pts))
open(os.path.join(out, 'sado.geo'), 'w').write('\n'.join(lines) + '\n')

# --- DEM
Z = 12
def tilexy(lat, lon):
    n = 2 ** Z
    return (lon + 180) / 360 * n, (1 - math.log(math.tan(math.radians(lat)) + 1 / math.cos(math.radians(lat))) / math.pi) / 2 * n
cache = {}
def elev(lat, lon):
    fx, fy = tilexy(lat, lon)
    tx, ty = int(fx), int(fy)
    k = (tx, ty)
    if k not in cache:
        im = Image.open(os.path.join(src, 'tiles', f'{Z}_{tx}_{ty}.png')).convert('RGB')
        cache[k] = im.load()
    px = cache[k]
    x = min(int((fx - tx) * 256), 255); y = min(int((fy - ty) * 256), 255)
    r, g, b = px[x, y]
    return r * 256 + g + b / 256 - 32768
X0, Y0, CELL = -22000.0, -34000.0, 200.0
NX, NY = 231, 331
hs = []
for j in range(NY):
    for i in range(NX):
        x = X0 + i * CELL; y = Y0 + j * CELL
        acc = 0.0
        for ox, oy in ((-50, -50), (50, -50), (-50, 50), (50, 50), (0, 0)):
            lat = LAT0 + (y + oy) / KY; lon = LON0 + (x + ox) / KX
            acc += elev(lat, lon)
        hs.append(int(round(max(-3000, min(3000, acc / 5)))))
with open(os.path.join(out, 'sado.dem'), 'wb') as f:
    f.write(b'SDEM' + struct.pack('<IIfff', NX, NY, X0, Y0, CELL) + struct.pack(f'<{len(hs)}h', *hs))
print('dem', NX, NY, 'max', max(hs), 'min', min(hs))
