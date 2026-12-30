"""Makes the buildings in assets/models. English, French and German, 12th century.

    blender -b --factory-startup -P art/buildings.py -- [--preview DIR] NAME...
"""

import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kit import MODELS, Kit, rotation, vec  # noqa: E402

import numpy as np  # noqa: E402

LIME = np.array((1.0, 0.97, 0.90))


def framed_wall(k, a, b, low, high, holes=(), posts=None, lime=LIME, thick=0.17, braces=True, rail=0.5):
    """Oak posts and rails with daub between them, limewashed."""
    a, b = np.array(a, float), np.array(b, float)
    length = np.linalg.norm(b - a)
    along = (b - a) / length
    out = vec(along[1], -along[0], 0)
    at = lambda u, z, o=0.0: vec(*(a + along * u), z) + out * o
    k.wall("plaster", a, b, low, high, thick, holes, tint=k.tone(1.0, 0.06) * lime, bulge=0.035)
    size = 0.19
    deep = thick + 0.09
    # The sill beam, broken where there is a door.
    doors = sorted((h[0], h[1]) for h in holes if h[2] < 0.05)
    ends = [-0.10, *[e for door in doors for e in door], length + 0.10]
    for s0, s1 in zip(ends[::2], ends[1::2]):
        k.beam([at(s0, low), at(s1, low)], deep, 0.20, tint=k.tone(0.8))
    k.beam([at(-0.16, high), at(length + 0.16, high)], deep + 0.03, 0.22, tint=k.tone(0.85))
    count = posts or max(2, round(length / 1.5) + 1)
    places = [length * i / (count - 1) for i in range(count)]
    # Posts stand beside openings, never across them.
    for i, u in enumerate(places):
        for h in holes:
            if h[0] - 0.12 < u < h[1] + 0.12:
                places[i] = h[0] - 0.09 if u - h[0] < h[1] - u else h[1] + 0.09
    places += [e for h in holes for e in (h[0] - 0.09, h[1] + 0.09) if h[3] - h[2] > 1.5]
    for u in sorted(set(round(p, 2) for p in places)):
        k.beam([at(u, low), at(u, high)], size, deep, up=out, tint=k.tone(0.9))
    middle = low + (high - low) * rail
    edges = sorted(set(round(p, 2) for p in places))
    for u0, u1 in zip(edges, edges[1:]):
        gap = [h for h in holes if h[0] < (u0 + u1) / 2 < h[1]]
        for h in gap:
            for v in (h[2], h[3]):
                if 0.1 < v < high - low - 0.1:
                    k.beam([at(u0, low + v), at(u1, low + v)], deep, 0.13, tint=k.tone(0.9))
        if not gap and u1 - u0 > 0.5:
            k.beam([at(u0, middle), at(u1, middle)], deep - 0.02, 0.15, tint=k.tone(0.9))
            if braces and (u0 == edges[0] or u1 == edges[-1]):
                # A curved brace, cut from a bent branch.
                s, e = (u0, u1) if u0 == edges[0] else (u1, u0)
                w = e - s
                curve = [(0.0, middle + 0.05), (0.22, middle + (high - middle) * 0.55), (0.8, high - 0.06)]
                k.beam([at(s + w * t, z) for t, z in curve], 0.15, deep - 0.03, up=out, tint=k.tone(0.85))


def window(k, a, b, u0, u1, low, high, shut=0.0, bars=3):
    """Wooden bars in an opening, with a pair of shutters swung open."""
    a, b = np.array(a, float), np.array(b, float)
    along = (b - a) / np.linalg.norm(b - a)
    out = vec(along[1], -along[0], 0)
    turn = math.atan2(along[1], along[0])
    at = lambda u, z, o=0.0: vec(*(a + along * u), z) + out * o
    for i in range(bars):
        u = u0 + (u1 - u0) * (i + 1) / (bars + 1)
        k.beam([at(u, low), at(u, high)], 0.045, tint=k.tone(0.7), rough=0.02)
    w = (u1 - u0) / 2
    for side, hinge in ((-1, u0 - 0.02), (1, u1 + 0.02)):
        swing = side * k.rng.uniform(0.05, 0.45)
        spin = rotation((0, 0, turn + swing))
        c = at(hinge, (low + high) / 2, 0.17) + spin @ vec(side * w / 2, 0, 0)
        k.planks(c, w, high - low, turn + swing, 0.035, count=2, ring=False)


def table(k, x, y, z, long=1.5, wide=0.75, turn=0.0):
    spin = rotation((0, 0, turn))
    at = lambda px, py, pz: vec(x, y, z) + spin @ vec(px, py, pz)
    for i in range(3):
        k.block("oak", at((i - 1) * wide / 3, 0, 0.76), (wide / 3 - 0.008, long, 0.055), turn, k.tone(1.15), rough=0.01)
    for sy in (-1, 1):
        for sx in (-1, 1):
            k.beam([at(sx * wide * 0.42, sy * long * 0.38, 0), at(sx * wide * 0.25, sy * long * 0.38, 0.74)], 0.075, tint=k.tone(0.9))
        k.beam([at(-wide * 0.36, sy * long * 0.38, 0.3), at(wide * 0.36, sy * long * 0.38, 0.3)], 0.06, tint=k.tone(0.9))
    k.solid(at(0, 0, 0.39), (wide, long, 0.78), turn)


def bench(k, x, y, z, long=1.4, turn=0.0, face=1):
    """`face` is the side that people on it look towards."""
    spin = rotation((0, 0, turn))
    at = lambda px, py, pz: vec(x, y, z) + spin @ vec(px, py, pz)
    k.block("oak", at(0, 0, 0.44), (0.27, long, 0.05), turn, k.tone(1.1))
    for sy in (-1, 1):
        k.block("oak", at(0, sy * long * 0.38, 0.21), (0.24, 0.05, 0.42), turn, k.tone(0.9))
    k.solid(at(0, 0, 0.23), (0.28, long, 0.46), turn)
    for i in range(max(1, int(long / 0.8))):
        along = (i + 0.5) * long / max(1, int(long / 0.8)) - long / 2
        k.spot("seat", at(0, along, 0.47), turn + face * math.pi / 2)


def chair(k, x, y, z, turn=0.0):
    """Looks towards -Y before turning."""
    spin = rotation((0, 0, turn))
    at = lambda px, py, pz: vec(x, y, z) + spin @ vec(px, py, pz)
    k.block("oak", at(0, 0, 0.45), (0.44, 0.42, 0.05), turn, k.tone(1.1))
    for sx in (-1, 1):
        k.beam([at(sx * 0.18, -0.17, 0), at(sx * 0.18, -0.17, 0.44)], 0.055, tint=k.tone(0.9))
        k.beam([at(sx * 0.18, 0.18, 0), at(sx * 0.18, 0.18, 0.5), at(sx * 0.18, 0.24, 1.0)], 0.055, tint=k.tone(0.9))
    for h in (0.66, 0.90):
        k.block("oak", at(0, 0.19 + h * 0.04, h), (0.40, 0.03, 0.12), turn, k.tone(1.0))
    k.solid(at(0, 0, 0.23), (0.42, 0.42, 0.46), turn)
    k.spot("seat", at(0, -0.02, 0.48), turn)


def bed(k, x, y, z, turn=0.0, cover=(0.30, 0.09, 0.07)):
    spin = rotation((0, 0, turn))
    at = lambda px, py, pz: vec(x, y, z) + spin @ vec(px, py, pz)
    for sx in (-1, 1):
        k.block("oak", at(sx * 0.48, 0, 0.32), (0.06, 2.0, 0.22), turn, k.tone(0.9))
        for sy, tall in ((-1, 0.62), (1, 0.95)):
            k.beam([at(sx * 0.48, sy * 1.0, 0), at(sx * 0.48, sy * 1.0, tall)], 0.09, tint=k.tone(0.85))
    for sy, tall in ((-1, 0.45), (1, 0.7)):
        k.block("oak", at(0, sy * 1.0, tall), (0.92, 0.05, 0.3), turn, k.tone(0.9))
    k.lump("cloth", at(0, 0, 0.42), (0.98, 2.02, 0.22), np.array((0.75, 0.62, 0.38)), 0.05)
    k.lump("cloth", at(0, -0.25, 0.46), (1.12, 1.5, 0.25), np.array(cover) * 1.6, 0.07)
    k.lump("cloth", at(0, 0.76, 0.54), (0.7, 0.36, 0.2), np.array((0.85, 0.78, 0.62)), 0.06)
    k.solid(at(0, 0, 0.28), (1.0, 2.05, 0.56), turn)
    k.spot("bed", at(0, 0, 0.58), turn)


def chimney(k, x, y, low, high, wide=0.95, deep=0.7, mat="rubble"):
    k.wall(mat, (x - wide / 2, y), (x + wide / 2, y), low, high - 0.35, deep, tint=k.tone(0.9))
    k.block("ashlar", (x, y, high - 0.27), (wide + 0.14, deep + 0.14, 0.16), 0, k.tone(0.85))
    k.block(mat, (x, y, high - 0.08), (wide * 0.7, deep * 0.7, 0.3), 0, k.tone(0.55))


def footing(k, w, d, base, gaps=(), low=-0.7, thick=0.42, corners=True):
    """Low stone walls under a timber frame. `gaps` are door openings in the
    front, as (from, to) in x."""
    edges = [-w, *[e for g in gaps for e in g], w]
    runs = [((a, -d), (b, -d)) for a, b in zip(edges[::2], edges[1::2])]
    for a, b in runs + [((w, -d), (w, d)), ((w, d), (-w, d)), ((-w, d), (-w, -d))]:
        k.wall("rubble", a, b, low, base, thick, tint=k.tone(0.95), bulge=0.04)
    if corners:
        for sx in (-1, 1):
            for sy in (-1, 1):
                k.quoins(sx * (w + thick / 2), sy * (d + thick / 2), low, base + 0.01, sx, sy)


def ground_floor(k, w, d, z, mat="rubble", tint=(0.75, 0.66, 0.52)):
    p = np.array([[(-w, -d, z), (w, -d, z)], [(-w, d, z), (w, d, z)]], float)
    rows, cols = np.linspace(0, 1, max(3, int(d * 4))), np.linspace(0, 1, max(3, int(w * 4)))
    p = np.array([[(-w + 2 * w * u, -d + 2 * d * v, z) for u in cols] for v in rows])
    from kit import TILE
    k.grid(mat, p, p[..., :2] / TILE[mat], tint)
    k.solid((0, 0, z - 0.4), (2 * w, 2 * d, 0.8))


def steps(k, x, y, top, wide=1.4, out=-1, count=1):
    """Worn stones up to a door."""
    for i in range(count):
        z = top * (count - i) / (count + 1)
        yy = y + out * (0.3 + 0.32 * i)
        k.block("ashlar", (x, yy, z - 0.2), (wide, 0.42, 0.4), 0, k.tone(0.85), rough=0.02, bevel=0.03, solid=True)


def frame_gable(k, w, y, high, peak, lime, mat="plaster", thick=0.15):
    """The end of a roof, with posts, a collar and struts."""
    a, b = ((-w, y), (w, y)) if y < 0 else ((w, y), (-w, y))
    k.gable(mat, a, b, high, peak - 0.05, thick, k.tone(0.92) * lime)
    rise = peak - high
    k.beam([(0, y, high), (0, y, peak - 0.1)], 0.17, 0.24, up=(0, 1, 0))
    for sx in (-1, 1):
        k.beam([(sx * w * 0.62, y, high), (sx * w * 0.10, y, high + rise * 0.62)], 0.14, 0.22, up=(0, 1, 0))
    k.beam([(-w * 0.52, y, high + rise * 0.48), (w * 0.52, y, high + rise * 0.48)], 0.23, 0.14)


def cottage(name, seed, width, depth, tall=2.35, pitch=0.90, lime=LIME, preview=None):
    """One room under thatch, the door in the middle of the front."""
    k = Kit(seed)
    w, d = width / 2, depth / 2
    base, floor, door = 0.42, 0.12, 0.66
    footing(k, w, d, base, [(-door - 0.1, door + 0.1)])
    ground_floor(k, w - 0.1, d + 0.15, floor)
    steps(k, 0, -d - 0.2, 0.2, 1.5)
    high = base + tall
    framed_wall(k, (-w, -d), (w, -d), base, high, [(w - door, w + door, 0.0, 1.78)], posts=4, lime=lime)
    side = (d - 0.42, d + 0.42, 0.95, 1.62)
    for a, b in (((w, -d), (w, d)), ((-w, d), (-w, -d))):
        framed_wall(k, a, b, base, high, [side], lime=lime)
        window(k, a, b, side[0], side[1], base + side[2], base + side[3])
    framed_wall(k, (w, d), (-w, d), base, high, lime=lime)
    # The door stands open against the wall inside.
    k.planks((door - 0.10, -d + 0.73, floor + 1.02), 1.24, 1.98, math.pi / 2 - 0.12, 0.055)
    peak = high + w * math.tan(pitch)
    for y in (-d, d):
        frame_gable(k, w, y, high, peak, lime)
    k.roof("thatch", width + 0.1, -d, d, high + 0.02, pitch, over=0.5, sag=0.13, ends=0.42)
    for y in (-d * 0.36, d * 0.36):
        k.beam([(-w, y, high - 0.05), (w, y, high - 0.05)], 0.18, 0.22, tint=k.tone(0.7))
    x = w * 0.45
    chimney(k, x, d + 0.32, -0.5, peak + 0.75)
    hearth(k, x, d - 0.45, floor)
    bed(k, -w + 0.78, d - 1.35, floor)
    table(k, w - 0.85, -d * 0.18, floor, 1.4)
    k.spot("table", (w - 0.85, -d * 0.18, floor + 0.80))
    bench(k, w - 1.55, -d * 0.18, floor, 1.2)
    chair(k, w - 0.85, -d * 0.18 + 0.98, floor)
    k.finish(name, preview=preview)


def hearth(k, x, y, floor, wide=1.5):
    k.wall("rubble", (x - wide / 2, y), (x + wide / 2, y), floor, floor + 0.3, 0.8, tint=k.tone(0.6))
    k.block("ashlar", (x, y, floor + 0.32), (wide + 0.05, 0.85, 0.07), 0, k.tone(0.5))
    for i in range(3):
        k.beam([(x - 0.3, y + 0.12 * (i - 1), floor + 0.42), (x + 0.3, y - 0.1 * (i - 1), floor + 0.45)], 0.10, tint=k.tone(0.25))
    k.spot("hearth", (x, y, floor + 0.40))


def inn(name, preview):
    """Two storeys: stone below, a jettied timber frame above, under tiles."""
    k = Kit(20)
    w, d, floor = 4.6, 3.6, 0.22
    mid, high = 3.05, 5.55
    door = 0.76
    front = [(w - door, w + door, 0.72, 0.7 + 2.35), (1.0, 2.0, 1.75, 2.75), (2 * w - 2.0, 2 * w - 1.0, 1.75, 2.75)]
    k.wall("rubble", (-w, -d), (w, -d), -0.5, mid, 0.5, front, bulge=0.04)
    sides = [(1.6, 2.5, 1.75, 2.7), (4.7, 5.6, 1.75, 2.7)]
    for a, b in (((w, -d), (w, d)), ((-w, d), (-w, -d))):
        k.wall("rubble", a, b, -0.5, mid, 0.5, sides, bulge=0.04)
        for h in sides:
            window(k, a, b, h[0], h[1], -0.5 + h[2], -0.5 + h[3], bars=4)
    k.wall("rubble", (w, d), (-w, d), -0.5, mid, 0.5, bulge=0.04)
    for h in front[1:]:
        window(k, (-w, -d), (w, -d), h[0], h[1], -0.5 + h[2], -0.5 + h[3], bars=4)
        k.block("oak", (-w + (h[0] + h[1]) / 2, -d, -0.5 + h[3] + 0.1), (1.35, 0.58, 0.2), 0, k.tone(0.85))
    k.block("oak", (0, -d, 2.62), (2.0, 0.6, 0.24), 0, k.tone(0.85))
    for sx in (-1, 1):
        for sy in (-1, 1):
            k.quoins(sx * (w + 0.25), sy * (d + 0.25), -0.5, mid, sx, sy)
        k.beam([(sx * (door + 0.02), -d, floor), (sx * (door + 0.02), -d, 2.55)], 0.14, 0.52, up=(0, 1, 0))
    ground_floor(k, w - 0.2, d + 0.2, floor, "ashlar", (0.7, 0.62, 0.5))
    steps(k, 0, -d - 0.25, floor + 0.02, 1.8)
    # The road in front lies lower.
    k.block("ashlar", (0, -d - 0.92, -0.17), (2.1, 0.5, 0.4), 0, k.tone(0.8), rough=0.02, bevel=0.03, solid=True)
    k.planks((door - 0.08, -d + 0.97, floor + 1.12), 1.42, 2.2, math.pi / 2 - 0.1, 0.06)
    # Upper floor, standing out over the front on the ends of its joists.
    jut = 0.55
    for x in np.linspace(-w + 0.1, w - 0.1, 12):
        k.beam([(x, -d - jut - 0.12, mid + 0.06), (x, d, mid + 0.06)], 0.17, 0.2, tint=k.tone(0.75))
    for i in range(18):
        x = -w + (i + 0.5) * 2 * w / 18
        k.block("oak", (x, -jut / 2, mid + 0.18), (2 * w / 18 - 0.01, 2 * d + jut, 0.05), 0, k.tone(0.95))
    k.solid((0, 0, mid + 0.1), (2 * w, 2 * d + jut, 0.2))
    low, y0 = mid + 0.28, -d - jut
    ups = [(u, u + 0.9, 0.85, 1.65) for u in (1.0, 4.15, 7.3)]
    framed_wall(k, (-w, y0), (w, y0), low, high, ups, posts=8)
    for h in ups:
        window(k, (-w, y0), (w, y0), h[0], h[1], low + h[2], low + h[3])
    for a, b in (((w, y0), (w, d)), ((-w, d), (-w, y0))):
        framed_wall(k, a, b, low, high, posts=6)
    framed_wall(k, (w, d), (-w, d), low, high, posts=7)
    # The ridge runs front to back, so the gable faces the road.
    pitch = 0.80
    peak = high + w * math.tan(pitch)
    for y in (y0, d):
        a, b = ((-w, y), (w, y)) if y < 0 else ((w, y), (-w, y))
        k.gable("plaster", a, b, high, peak - 0.05, 0.15, k.tone(0.92) * LIME)
        rise = peak - high
        for t in (-0.6, -0.3, 0, 0.3, 0.6):
            k.beam([(t * w, y, high), (t * w, y, high + rise * (0.93 - abs(t)))], 0.16, 0.24, up=(0, 1, 0))
        for f in (0.3, 0.6):
            k.beam([(-w * (0.96 - f), y, high + rise * f), (w * (0.96 - f), y, high + rise * f)], 0.23, 0.15)
    k.roof("tiles", 2 * w + 0.1, y0, d, high + 0.02, pitch, over=0.45, sag=0.10, ends=0.35)
    chimney(k, w * 0.5, d + 0.35, -0.5, peak + 0.6, 1.5, 0.8)
    hearth(k, w * 0.5, d - 0.65, floor, 1.9)
    # Inside: tables, a counter with barrels behind it.
    for i, (x, y) in enumerate(((-2.7, -1.6), (2.7, -1.6))):
        table(k, x, y, floor, 1.9, 0.85)
        k.spot(f"table{i}", (x, y, floor + 0.80))
        for sx in (-1, 1):
            bench(k, x + sx * 0.78, y, floor, 1.7, face=-sx)
    for i in range(4):
        k.block("oak", (-2.6, 1.45 + 0.17 * i, floor + 1.06), (2.6, 0.165, 0.06), 0, k.tone(1.1))
    k.wall("oak", (-3.9, 1.5), (-1.3, 1.5), floor, floor + 1.03, 0.06, tint=k.tone(0.9))
    k.solid((-2.6, 1.7, floor + 0.55), (2.6, 0.68, 1.1))
    k.spot("counter", (-2.6, 1.7, floor + 1.10))
    k.spot("keeper", (-2.6, 2.35, floor))
    for x in (-3.9, -3.2):
        barrel_at(k, x, d - 0.65, floor)
    bed(k, w - 0.85, 1.15, floor, cover=(0.10, 0.14, 0.26))
    # A sign on an iron arm.
    k.beam([(w + 0.05, -d - jut, 3.9), (w + 1.35, -d - jut, 3.95)], 0.09, 0.11)
    k.beam([(w + 0.05, -d - jut, 3.3), (w + 0.75, -d - jut, 3.88)], 0.07, 0.08)
    for dx in (0.6, 1.2):
        k.ring((w + dx, -d - jut, 3.82), 0.05, 0.008, (1, 0, 0))
    k.planks((w + 0.9, -d - jut, 3.42), 0.85, 0.65, 0, 0.045, count=3, ring=False, tint=1.1)
    k.lathe("iron", (w + 0.9, -d - jut - 0.045, 3.30), [(0, 0.10), (0.06, 0.12), (0.2, 0.11), (0.2, 0.0)], 12, (0.9, 0.6, 0.2))
    k.finish(name, preview=preview)


def barrel_at(k, x, y, z, size=1.0, solid=True, tint=1.0):
    staves = [(h * size, r * size) for h, r in ((0.0, 0.27), (0.12, 0.305), (0.3, 0.335), (0.45, 0.345), (0.6, 0.335), (0.78, 0.305), (0.9, 0.27))]
    k.lathe("oak", (x, y, z), staves, 18, k.tone(1.0) * tint)
    k.lathe("oak", (x, y, z + 0.85 * size), [(0, 0.27 * size), (0.001, 0.0)], 18, k.tone(0.8))
    for h, r in ((0.06, 0.295), (0.24, 0.336), (0.62, 0.336), (0.80, 0.302)):
        k.lathe("iron", (x, y, z + h * size), [(0, r * size), (0.045 * size, (r + 0.004) * size)], 18, 0.12)
    if solid:
        k.solid((x, y, z + 0.45 * size), (0.6 * size, 0.6 * size, 0.9 * size))


def smithy(name, preview):
    k = Kit(30)
    w, d, high, floor = 2.7, 2.2, 2.75, 0.06
    ground_floor(k, w + 0.2, d + 0.2, floor, "rubble", (0.45, 0.42, 0.38))
    k.wall("rubble", (w, d), (-w, d), -0.5, high, 0.45, bulge=0.05)
    k.wall("rubble", (-w, d), (-w, -0.4), -0.5, high, 0.45, bulge=0.05)
    k.quoins(-w - 0.22, d + 0.22, -0.5, high, -1, 1)
    k.quoins(w + 0.22, d + 0.22, -0.5, high, 1, 1)
    for x, y in ((-w, -d), (0, -d), (w, -d), (w, 0)):
        k.block("ashlar", (x, y, 0.05), (0.42, 0.42, 0.4), 0, k.tone(0.8), bevel=0.03)
        k.beam([(x, y, 0.2), (x, y, high)], 0.22, solid=True)
        for sx in (-1, 1):
            if abs(x + sx * 0.7) < w + 0.1 and y == -d:
                k.beam([(x, y, high - 0.75), (x + sx * 0.7, y, high - 0.08)], 0.12)
    k.beam([(-w - 0.2, -d, high), (w + 0.2, -d, high)], 0.24)
    k.beam([(w, -d - 0.2, high), (w, d, high)], 0.24)
    k.beam([(-w, -d - 0.2, high), (-w, d, high)], 0.24)
    pitch = 0.78
    peak = high + w * math.tan(pitch)
    for y in (-d, d):
        a, b = ((-w, y), (w, y)) if y < 0 else ((w, y), (-w, y))
        k.gable("oak", a, b, high, peak, 0.08, 0.8)
    k.roof("tiles", 2 * w + 0.2, -d, d, high + 0.08, pitch, ends=0.4)
    # The forge, with its hood and bellows.
    x = -1.2
    k.wall("rubble", (x - 0.95, 1.35), (x + 0.95, 1.35), floor, 0.85, 1.2, tint=k.tone(0.55))
    k.block("ashlar", (x, 1.35, 0.88), (2.0, 1.3, 0.09), 0, k.tone(0.4))
    for sx in (-1, 1):
        k.wall("rubble", (x + sx * 0.8, 0.95), (x + sx * 0.8, 2.0), 0.9, 1.75, 0.28, tint=k.tone(0.45))
    k.wall("rubble", (x - 0.95, 1.05), (x + 0.95, 1.05), 1.7, 2.45, 0.35, tint=k.tone(0.5))
    chimney(k, x, 1.75, 2.2, peak + 1.0, 1.2, 0.85)
    k.lump("rock", (x, 1.25, 0.95), (0.9, 0.7, 0.2), 0.10, 0.2)
    k.spot("forge", (x, 1.22, 1.02))
    k.lump("cloth", (x + 1.45, 1.4, 0.75), (0.55, 1.1, 0.42), (0.35, 0.2, 0.12), 0.05)
    k.block("oak", (x + 1.45, 1.4, 1.0), (0.5, 1.15, 0.05), 0, k.tone(0.8), tilt=(0.12, 0))
    k.solid((x + 1.45, 1.4, 0.5), (0.6, 1.1, 1.0))
    # Anvil on an oak block.
    a = vec(0.75, -0.35, floor)
    k.lathe("oak", a, [(0, 0.29), (0.3, 0.27), (0.52, 0.28), (0.52, 0.0)], 14, 0.8, 0.02)
    k.block("iron", a + (0, 0, 0.58), (0.30, 0.22, 0.12), 0, 0.16)
    k.block("iron", a + (0, 0, 0.68), (0.20, 0.13, 0.14), 0, 0.16)
    k.block("iron", a + (0, 0, 0.79), (0.52, 0.17, 0.11), 0, 0.24)
    k.beam([a + (-0.25, 0, 0.80), a + (-0.44, 0, 0.80), a + (-0.56, 0, 0.82)], 0.09, 0.08, mat="iron", tint=0.24)
    k.solid(a + (0, 0, 0.42), (0.6, 0.5, 0.84))
    k.spot("smith", a + (0, -0.95, 0))
    k.spot("anvil", a + (0, 0, 0.84))
    # A rack for swords and a stand for mail on the wall side.
    table(k, 2.0, 1.1, floor, 1.6)
    k.spot("table", (2.0, 1.1, floor + 0.80))
    for z in (0.75, 1.35):
        k.beam([(-w + 0.42, -0.2, z), (-w + 0.42, 0.75, z)], 0.07)
    for y in (-0.25, 0.78):
        k.beam([(-w + 0.42, y, floor), (-w + 0.42, y, 1.5)], 0.08)
    k.spot("rack", (-w + 0.55, 0.28, 0.80))
    k.beam([(2.1, -1.35, floor), (2.1, -1.35, 1.42)], 0.09)
    k.beam([(1.82, -1.35, 1.30), (2.38, -1.35, 1.30)], 0.08)
    k.block("oak", (2.1, -1.35, floor + 0.05), (0.5, 0.5, 0.08), 0, k.tone(0.8))
    k.spot("armour", (2.1, -1.35, 0.95))
    barrel_at(k, 0.2, 1.75, floor, 0.9)
    k.finish(name, preview=preview)


def round_window(k, x, y, z, r, tall, deep, side=0):
    """A small round-headed opening with dressed stone round it. Dark inside."""
    turn = side
    spin = rotation((0, 0, turn))
    at = lambda a, b, c: vec(x, y, z) + spin @ vec(a, b, c)
    k.arch("ashlar", at(0, 0, tall), r, 0.24, deep + 0.10, turn, stones=7)
    for sx in (-1, 1):
        for i in range(max(1, round(tall / 0.35))):
            h = tall / max(1, round(tall / 0.35))
            k.block("ashlar", at(sx * (r + 0.12), 0, h * (i + 0.5)), (0.24, deep + 0.10, h - 0.01), turn, k.tone(1.0, 0.12))
    k.block("ashlar", at(0, 0, -0.07), (2 * r + 0.6, deep + 0.2, 0.14), turn, k.tone(0.95))


def church(name, preview):
    """A small Norman church: nave, round chancel arch, and a bell tower."""
    k = Kit(40)
    w, d, high, floor = 2.9, 5.0, 4.4, 0.15
    slits = [(u, u + 0.44, 2.4, 3.7) for u in (1.6, 4.8, 8.0)]
    for a, b in (((w, -d), (w, d)), ((-w, d), (-w, -d))):
        k.wall("rubble", a, b, -0.5, high, 0.7, slits, tint=k.tone(1.05), bulge=0.03)
    k.wall("rubble", (w, d), (-w, d), -0.5, high, 0.7, [(w - 0.35, w + 0.35, 2.4, 3.8)], tint=k.tone(1.05), bulge=0.03)
    for sx in (-1, 1):
        for y in (-d + 1.82, -d + 5.02, -d + 8.22):
            round_window(k, sx * w, y, 1.9, 0.22, 1.08, 0.7, math.pi / 2)
        for y in (-3.4, 0, 3.4, 4.85):
            for z0, z1, out in ((-0.5, 2.4, 0.38), (2.4, 3.6, 0.22)):
                k.wall("ashlar", (sx * (w + 0.35 + out / 2), y - 0.32), (sx * (w + 0.35 + out / 2), y + 0.32), z0, z1, out, tint=k.tone(0.95), step=0.6)
    round_window(k, 0, d, 1.9, 0.35, 1.08, 0.7)
    door = 0.72
    k.wall("rubble", (-w, -d), (w, -d), -0.5, high, 0.8, [(w - door, w + door, 0.6, 3.15)], tint=k.tone(1.05), bulge=0.03)
    # Round-headed doorway in three stepped orders, the middle one on columns.
    for i, out in enumerate((0.0, 0.16, 0.32)):
        r = door + 0.02 + 0.2 * i
        k.arch("ashlar", (0, -d - 0.40 - 0.10 + i * 0.09, 2.0), r, 0.21, 0.36, stones=11 + 2 * i)
        for sx in (-1, 1):
            if i == 1:
                k.lathe("ashlar", (sx * (r + 0.1), -d - 0.45, floor), [(0, 0.13), (0.12, 0.13), (0.15, 0.09), (1.55, 0.085), (1.62, 0.11), (1.85, 0.15)], 12)
            else:
                k.wall("ashlar", (sx * (r + 0.105) - 0.105, -d - 0.5 + i * 0.09), (sx * (r + 0.105) + 0.105, -d - 0.5 + i * 0.09), -0.3, 2.0, 0.36, solid=False)
    k.wall("ashlar", (-door, -d + 0.1), (door, -d + 0.1), 2.0, 2.75, 0.25, tint=k.tone(0.9), solid=False)
    k.planks((door - 0.06, -d + 1.05, floor + 0.95), 1.35, 1.9, math.pi / 2 - 0.08, 0.07)
    ground_floor(k, w, d + 0.3, floor, "ashlar", (0.8, 0.74, 0.62))
    steps(k, 0, -d - 0.7, floor + 0.02, 1.9)
    pitch = 0.88
    peak = high + w * math.tan(pitch)
    k.gable("rubble", (w + 0.0, d), (-w, d), high, peak, 0.7, k.tone(1.05))
    k.gable("rubble", (-w, -d), (w, -d), high, peak, 0.7, k.tone(1.05))
    k.roof("tiles", 2 * w + 0.7, -d, d, high + 0.02, pitch, over=0.25, ends=0.42, sag=0.07)
    # Bellcote on the front gable.
    for sx in (-1, 1):
        k.wall("ashlar", (sx * 0.75 - 0.2, -d), (sx * 0.75 + 0.2, -d), peak - 0.9, peak + 1.35, 0.6)
    k.arch("ashlar", (0, -d, peak + 1.3), 0.55, 0.3, 0.6, stones=9)
    k.lathe("iron", (0, -d, peak + 0.85), [(0, 0.30), (0.08, 0.25), (0.3, 0.19), (0.42, 0.12), (0.46, 0.0)], 16, (0.32, 0.24, 0.10))
    k.beam([(-0.7, -d, peak + 1.34), (0.7, -d, peak + 1.34)], 0.09)
    k.beam([(0, -d, peak + 2.1), (0, -d, peak + 3.0)], 0.07, mat="iron", tint=0.12)
    k.beam([(-0.27, -d, peak + 2.7), (0.27, -d, peak + 2.7)], 0.07, mat="iron", tint=0.12)
    # Altar, benches, and a lectern for the book.
    k.block("ashlar", (0, d - 1.2, floor + 0.5), (1.7, 0.8, 1.0), 0, k.tone(1.0), solid=True)
    k.block("cloth", (0, d - 1.2, floor + 1.02), (1.5, 0.9, 0.04), 0, (0.5, 0.08, 0.07))
    k.spot("altar", (0, d - 1.2, floor + 1.05))
    k.beam([(-1.5, d - 1.9, floor), (-1.5, d - 1.9, floor + 1.05)], 0.12)
    k.block("oak", (-1.5, d - 1.9, floor + 0.04), (0.5, 0.5, 0.08), 0, k.tone(0.9))
    k.block("oak", (-1.5, d - 1.95, floor + 1.12), (0.55, 0.42, 0.04), 0, k.tone(1.0), tilt=(0.45, 0), solid=True)
    k.spot("lectern", (-1.5, d - 1.95, floor + 1.18))
    k.spot("priest", (0.9, d - 2.2, floor))
    for y in (-2.6, -1.3, 0.0, 1.3):
        for sx in (-1, 1):
            k.block("oak", (sx * 1.55, y, floor + 0.44), (1.6, 0.3, 0.06), 0, k.tone(1.0))
            for e in (-0.65, 0.65):
                k.block("oak", (sx * 1.55 + e, y, floor + 0.2), (0.06, 0.28, 0.42), 0, k.tone(0.9))
            k.solid((sx * 1.55, y, floor + 0.23), (1.6, 0.3, 0.46))
    for z, sx in ((1.7, 1), (1.7, -1)):
        pass
    k.finish(name, preview=preview)


def mill(name, preview):
    """A post mill: a boarded house that turns on a great post."""
    k = Kit(50)
    top = 2.9
    for turn in (math.pi / 4, 3 * math.pi / 4):
        c, s = math.cos(turn), math.sin(turn)
        k.beam([(-2.5 * c, -2.5 * s, 0.55), (2.5 * c, 2.5 * s, 0.55)], 0.32, tint=k.tone(0.85))
        for e in (-1, 1):
            k.block("ashlar", (e * 2.3 * c, e * 2.3 * s, 0.05), (0.8, 0.8, 0.9), turn, k.tone(0.9), bevel=0.04, solid=True)
            k.beam([(e * 2.2 * c, e * 2.2 * s, 0.7), (e * 0.25 * c, e * 0.25 * s, top - 0.2)], 0.24, tint=k.tone(0.85), solid=True)
    k.beam([(0, 0, 0.5), (0, 0, top + 0.3)], 0.62, bevel=0.29, solid=True)
    w, d, high = 1.75, 2.05, top + 4.4
    for i in range(9):
        k.block("oak", (-w + (i + 0.5) * 2 * w / 9, 0, top + 0.12), (2 * w / 9 - 0.01, 2 * d, 0.1), 0, k.tone(0.9))
    k.solid((0, 0, top + 0.1), (2 * w, 2 * d, 0.2))
    for y in (-1.2, 1.2):
        k.beam([(-w, y, top), (w, y, top)], 0.26)

    def boards(a, b, low, high, holes=()):
        a, b = np.array(a, float), np.array(b, float)
        length = np.linalg.norm(b - a)
        along = (b - a) / length
        n = round(length / 0.22)
        for i in range(n):
            u = (i + 0.5) * length / n
            spans = [(low, high)]
            for u0, u1, v0, v1 in holes:
                if u0 < u < u1:
                    spans = [(low, v0), (v1, high)]
            for z0, z1 in spans:
                if z1 - z0 > 0.1:
                    p = a + along * u
                    jag = k.rng.uniform(-0.06, 0.03)
                    k.block("oak", (*p, (z0 + z1) / 2 + jag / 2), (length / n - 0.006, 0.055, z1 - z0 - jag), math.atan2(along[1], along[0]), k.tone(1.05, 0.22), rough=0.008, bevel=0.006)
        k.solid(((a + b) / 2)[[0, 1]].tolist() + [(low + high) / 2], (length, 0.1, high - low), math.atan2(along[1], along[0]))

    boards((-w, -d), (w, -d), top, high, [(1.35, 2.15, top + 1.6, top + 2.2)])
    boards((w, -d), (w, d), top, high, [(1.6, 2.4, top + 1.6, top + 2.2)])
    boards((w, d), (-w, d), top, high, [(1.25, 2.25, top + 0.15, top + 2.0)])
    boards((-w, d), (-w, -d), top, high)
    for x in (-w, w):
        for y in (-d, d):
            k.beam([(x, y, top - 0.1), (x, y, high)], 0.2)
        k.beam([(x, -d, high), (x, d, high)], 0.2)
    pitch = 0.92
    peak = high + w * math.tan(pitch)
    for y in (-d, d):
        a, b = ((-w, y), (w, y)) if y < 0 else ((w, y), (-w, y))
        k.gable("oak", a, b, high, peak, 0.08, k.tone(1.0))
    k.roof("thatch", 2 * w + 0.15, -d, d, high, pitch, over=0.3, ends=0.3, thick=0.26, sag=0.04)
    # Ladder at the back, and the long tail pole that turns the mill.
    for sx in (-0.42, 0.42):
        k.beam([(sx, d + 2.6, 0.0), (sx, d + 0.05, top + 0.15)], 0.09, 0.2)
    for i in range(11):
        t = (i + 0.7) / 11.3
        k.block("oak", (0, d + 2.6 - 2.55 * t, (top + 0.15) * t), (0.86, 0.24, 0.05), 0, k.tone(1.0))
    k.solid((0, d + 1.32, (top + 0.1) / 2 - 0.02), (0.95, 3.95, 0.12), 0, (-math.atan2(top + 0.15, 2.55), 0))
    k.beam([(0.95, d, top + 0.3), (0.95, d + 4.2, 0.9)], 0.17)
    k.beam([(0, -d - 0.75, high - 0.1), (0, 0.3, high + 0.12)], 0.36, bevel=0.29, tint=k.tone(0.7))
    k.spot("sails", (0, -d - 0.62, high - 0.07))
    # Two worn millstones left leaning on the trestle, and sacks.
    for (x, y, lean, turn) in ((1.7, -1.0, 1.25, 0.5), (2.2, -0.4, 0.06, 0.0)):
        millstone(k, (x, y, 0.62 if lean > 0.5 else 0.12), lean, turn)
    for x, y in ((-1.4, 1.4), (-1.0, 1.75), (-1.7, 1.85)):
        k.lump("cloth", (x, y, 0.32), (0.5, 0.42, 0.72), (0.62, 0.52, 0.36), 0.08)
    k.spot("miller", (0.6, -2.9, 0))
    k.finish(name, preview=preview)


def millstone(k, at, lean, turn):
    spin = rotation((lean, 0, turn))
    a = np.linspace(0, math.tau, 33)
    profile = [(-0.12, 0.10), (-0.12, 0.60), (-0.09, 0.64), (0.09, 0.64), (0.12, 0.60), (0.12, 0.10), (-0.12, 0.10)]
    p = np.array([[vec(math.cos(t) * r, math.sin(t) * r, h) for t in a] for h, r in profile])
    groove = 0.012 * (np.sin(a * 12) > 0.6)
    p[1:-1, :, 2] -= np.sign(p[1:-1, :, 2]) * groove * (np.array([1, 0, 0, 1, 1])[:, None])
    uv = np.stack([p[..., 0] + p[..., 2], p[..., 1]], -1) / 3.0
    k.grid("rock", np.array(at) + p @ spin.T, uv, k.tone(1.25))
    k.solid(at, (1.25, 1.25, 0.25), turn, (lean, 0))


def sails(name, preview):
    """The mill's four sails, centred so that the game can turn them."""
    k = Kit(51)
    for i in range(4):
        spin = rotation((0, i * math.pi / 2 + 0.4, 0))
        at = lambda x, y, z: spin @ vec(x, y, z)
        k.beam([at(0, 0, 0), at(0, 0, 5.4)], 0.17, 0.15, up=spin @ vec(0, 1, 0))
        for j in range(12):
            z = 1.1 + j * 0.38
            k.beam([at(-0.25, 0.07, z), at(1.25, -0.10, z)], 0.045, tint=k.tone(0.9))
        for x, y in ((1.22, -0.10), (0.6, -0.03)):
            k.beam([at(x, y, 1.05), at(x, y, 5.32)], 0.045, tint=k.tone(0.9))
        rows, cols = np.linspace(1.2, 5.2, 14), np.linspace(0.05, 1.2, 6)
        torn = 5.2 if i != 2 else 3.6
        p = np.array([[at(x, -0.07 - 0.10 * x + 0.05 * math.sin(z * 3 + x * 4), min(z, torn + 0.25 * math.sin(x * 9))) for x in cols] for z in rows])
        uv = np.array([[(x, z) for x in cols] for z in rows])
        k.grid("cloth", p, uv, (1.0, 0.88, 0.66))
    k.lathe("iron", (0, 0, 0), [(-0.16, 0.0), (-0.16, 0.22), (0.16, 0.22), (0.16, 0.0)], 12, 0.12)
    k.finish(name, ground=False, preview=preview)


def abandoned(name, preview):
    """A cottage nobody has mended: half the roof is down and a wall has gone."""
    k = Kit(60)
    w, d, base, floor, high = 2.9, 2.6, 0.5, 0.06, 2.75
    old = np.array((0.68, 0.70, 0.60))
    footing(k, w, d, base, [(-0.7, 0.7)])
    ground_floor(k, w - 0.1, d + 0.1, floor, "rubble", (0.5, 0.50, 0.38))
    framed_wall(k, (-w, -d), (w, -d), base, high, [(w - 0.6, w + 0.6, 0.0, 1.75), (4.3, 5.2, 0.4, 1.9)], posts=4, lime=old)
    framed_wall(k, (-w, d), (-w, -d), base, high, [(1.0, 1.9, 0.9, 1.7)], lime=old)
    framed_wall(k, (w, d), (-w, d), base, high, [(0.4, 2.0, 0.0, 1.6)], lime=old, braces=False)
    broken = lambda u: base + 0.35 + 0.9 * max(0, math.sin(u * 1.1)) + 0.12 * math.sin(u * 7)
    k.wall("plaster", (w, -d), (w, d), base, high, 0.17, tint=old * 0.9, top=broken)
    for y, z in ((-d * 0.3, 1.9), (d * 0.35, 1.35), (d, high)):
        k.beam([(w, y, base), (w, y, z)], 0.19, 0.24)
    pitch = 0.88
    peak = high + w * math.tan(pitch)
    frame_gable(k, w, d, high, peak, old)
    k.roof("thatch", 2 * w + 0.1, 0.1, d, high, pitch, over=0.45, sag=0.05, ends=0.3)
    # Bare rafters over the rest, some fallen in.
    for y in np.arange(-d, 0, 0.75):
        for sx in (-1, 1):
            if k.rng.random() < 0.72:
                k.beam([(sx * (w + 0.35), y, high - 0.42), (sx * 0.03, y, peak - 0.1)], 0.11, 0.13, tint=k.tone(0.7), rough=0.025)
    k.beam([(0, -d - 0.2, peak), (0, 0.3, peak - 0.05)], 0.14, 0.18, tint=k.tone(0.7), rough=0.03)
    for a, b in (((1.9, -1.9, 0.15), (0.2, 0.3, 2.1)), ((-1.6, -2.0, 0.12), (1.2, -0.6, 0.35)), ((3.7, -0.6, 0.05), (2.2, 0.9, 1.5))):
        k.beam([a, b], 0.13, 0.15, tint=k.tone(0.6), rough=0.03, solid=True)
    for _ in range(9):
        p = vec(k.rng.uniform(-1.8, 2.2), k.rng.uniform(-2.0, 0.4), 0.10)
        k.lump("thatch", p, (k.rng.uniform(0.6, 1.4), k.rng.uniform(0.5, 1.1), 0.35), k.tone(0.7), 0.15)
    for _ in range(22):
        s = k.rng.uniform(0.15, 0.45)
        k.lump("rock", (w + k.rng.uniform(-0.4, 1.4), k.rng.uniform(-2.4, 2.4), 0.05), (s, s * 0.8, s * 0.6), k.tone(0.95), 0.1)
    chimney(k, -1.3, d + 0.32, -0.5, 4.3)
    hearth(k, -1.3, d - 0.45, floor)
    k.planks((-0.9, -d - 0.75, 0.06), 1.1, 1.8, 0.4, 0.055)
    table(k, -1.9, 0.4, floor, 1.2)
    k.spot("table", (-1.9, 0.4, floor + 0.80))
    k.spot("inside", (0.6, 1.2, floor))
    k.finish(name, preview=preview)


def ruin(name, preview):
    """What is left of a stone chapel in the woods."""
    k = Kit(61)
    w, d = 4.5, 3.5
    moss = np.array((0.78, 0.84, 0.66))

    def ragged(base, seed):
        return lambda u: max(0.35, base + 1.3 * math.sin(u * 0.9 + seed) + 0.5 * math.sin(u * 2.3 + seed * 2) + 0.16 * math.sin(u * 9 + seed))

    slit = lambda u: (u, u + 0.6, 1.6, 2.9)
    k.wall("rubble", (w, d), (-w, d), -0.6, 3.4, 0.62, [slit(4.2)], moss * k.tone(1.0), 0.06, top=ragged(3.6, 1.0))
    k.wall("rubble", (-w, d), (-w, -d), -0.6, 3.4, 0.62, [slit(3.0)], moss * k.tone(1.0), 0.06, top=ragged(3.0, 0.3))
    k.wall("rubble", (w, -d), (w, -0.5), -0.6, 3.4, 0.62, (), moss * k.tone(1.0), 0.06, top=ragged(1.9, 2.2))
    k.wall("rubble", (w, 1.4), (w, d), -0.6, 3.4, 0.62, (), moss * k.tone(1.0), 0.06, top=ragged(2.2, 0.2))
    k.wall("rubble", (-w, -d), (-1.1, -d), -0.6, 3.4, 0.7, (), moss * k.tone(1.0), 0.06, top=ragged(2.7, 0.6))
    k.wall("rubble", (1.1, -d), (w, -d), -0.6, 3.4, 0.7, (), moss * k.tone(1.0), 0.06, top=ragged(2.3, 1.4))
    for sx in (-1, 1):
        k.quoins(sx * 0.85, -d - 0.40, -0.3, 2.1, -sx, -1, moss)
        k.quoins(sx * 0.85, -d + 0.40, -0.3, 2.1, -sx, 1, moss)
    # Half of the door arch still stands.
    k.arch("ashlar", (0, -d, 2.1), 0.86, 0.32, 0.85, tint=moss, stones=6, start=math.pi * 0.42, stop=math.pi)
    for i in range(8):
        k.block("ashlar", (k.rng.uniform(-0.2, 2.4), -d - k.rng.uniform(0.4, 2.0), 0.08), (0.45, 0.32, 0.28), k.rng.random() * 6, moss * k.tone(1.0), (0.2, 0.3), 0.03, 0.03)
    for x in (-2.2, 0.0):
        k.lathe("ashlar", (x, 0.2, -0.2), [(0, 0.42), (0.3, 0.42), (0.36, 0.30), (1.1 if x else 2.4, 0.29), (1.15 if x else 2.5, 0.0)], 14, moss, 0.02)
        k.solid((x, 0.2, 0.6), (0.6, 0.6, 1.4 if x else 2.6))
    for _ in range(46):
        s = k.rng.uniform(0.14, 0.55)
        a = k.rng.random() * math.tau
        r = k.rng.uniform(0.75, 1.35)
        k.lump("rock", (math.cos(a) * w * r, math.sin(a) * d * r, 0.03), (s, s * 0.8, s * 0.65), moss * k.tone(1.0), 0.1)
    # The runaways have made a lean-to in one corner out of old roof timbers.
    for i in range(7):
        x = -w + 0.5 + i * 0.5
        k.beam([(x, 0.85, 1.35), (x, d - 0.2, 2.35)], 0.10, tint=k.tone(0.65), rough=0.03)
    for i in range(3):
        k.lump("thatch", (-w + 1.0 + i * 1.1, 2.0, 2.0), (1.5, 2.8, 0.35), k.tone(0.75), 0.08)
    k.solid((-w + 2.0, 2.1, 1.95), (3.4, 2.9, 0.15), 0, (0.38, 0))
    for x in (-w + 0.6, -w + 3.4):
        k.beam([(x, 0.9, 0), (x, 0.9, 1.45)], 0.13, rough=0.03, solid=True)
    k.beam([(-w + 0.4, 0.9, 1.4), (-w + 3.7, 0.9, 1.4)], 0.12, rough=0.03)
    for i in range(2):
        k.lump("cloth", (-w + 1.2 + i * 1.1, 2.3, 0.08), (0.8, 1.8, 0.2), (0.42, 0.34, 0.25), 0.08)
        k.spot("bed", (-w + 1.2 + i * 1.1, 2.3, 0.18))
    k.spot("inside", (-2.0, 1.4, 0))
    k.spot("fire", (0.8, -0.8, 0))
    k.spot("chest", (3.4, 2.5, 0))
    k.finish(name, preview=preview)


def townhouse(name, seed, width, depth, storeys, stone, mat, preview, lime=LIME):
    """Tall and narrow, gable to the street, each floor leaning further out."""
    k = Kit(seed)
    w, d = width / 2, depth / 2
    z, y0, low = 2.9, -d, -0.5
    door = (0.7, 1.7, 0.6, 2.75)
    holes = [door, (width - 1.7, width - 0.8, 1.55, 2.4)]
    if stone:
        k.wall("ashlar" if stone == 2 else "rubble", (-w, -d), (w, -d), low, z, 0.45, holes, bulge=0.03)
        for a, b in (((w, -d), (w, d)), ((w, d), (-w, d)), ((-w, d), (-w, -d))):
            k.wall("rubble", a, b, low, z, 0.45, bulge=0.03)
        for sx in (-1, 1):
            k.quoins(sx * (w + 0.22), -d - 0.22, low, z, sx, -1)
    else:
        footing(k, w, d, 0.1, [(-w + 0.65, -w + 1.75)])
        framed_wall(k, (-w, -d), (w, -d), 0.1, z, [(door[0], door[1], 0.0, 2.15), (width - 1.7, width - 0.8, 1.0, 1.85)], posts=4, lime=lime)
        for a, b in (((w, -d), (w, d)), ((w, d), (-w, d)), ((-w, d), (-w, -d))):
            framed_wall(k, a, b, 0.1, z, lime=lime)
    window(k, (-w, -d), (w, -d), width - 1.7, width - 0.8, 1.08, 1.92, bars=3)
    k.planks((-w + 1.2, -d + 0.02, 1.15), 0.98, 2.1, 0, 0.07)
    k.solid((-w + 1.2, -d, 1.1), (1.0, 0.2, 2.2))
    steps(k, -w + 1.2, -d - 0.2, 0.18, 1.3)
    for s in range(storeys):
        y1 = y0 - 0.42
        for x in np.linspace(-w + 0.08, w - 0.08, max(5, round(width / 0.65))):
            k.beam([(x, y1 - 0.12, z + 0.06), (x, y0 + 0.8, z + 0.06)], 0.15, 0.18, tint=k.tone(0.7))
        k.block("oak", (0, (y1 + d) / 2, z + 0.17), (width, d - y1, 0.06), 0, k.tone(0.6))
        base, top = z + 0.27, z + 2.55
        mid = [(width / 2 - 0.95, width / 2 - 0.1, 0.8, 1.6), (width / 2 + 0.1, width / 2 + 0.95, 0.8, 1.6)]
        framed_wall(k, (-w, y1), (w, y1), base, top, mid, posts=5, lime=lime)
        for h in mid:
            window(k, (-w, y1), (w, y1), h[0], h[1], base + h[2], base + h[3], bars=2)
        for a, b in (((w, y1), (w, d)), ((w, d), (-w, d)), ((-w, d), (-w, y1))):
            framed_wall(k, a, b, base, top, lime=lime, posts=4)
        z, y0 = top, y1
    pitch = 0.98
    peak = z + w * math.tan(pitch)
    frame_gable(k, w, y0, z, peak, lime)
    frame_gable(k, w, d, z, peak, lime)
    k.roof(mat, width + 0.1, y0, d, z + 0.02, pitch, over=0.3, ends=0.35, sag=0.08)
    chimney(k, w * 0.4, d - 0.6, z, peak + 0.9)
    k.solid((0, 0, 1.3), (width - 0.3, depth - 0.6, 2.6))
    k.finish(name, preview=preview)


def battlements(k, a, b, z, thick, every=1.5, tall=0.95):
    """Merlons along the outer edge of a wall top; `out` is to the right of a to b."""
    a, b = np.array(a, float), np.array(b, float)
    length = np.linalg.norm(b - a)
    along = (b - a) / length
    turn = math.atan2(along[1], along[0])
    n = max(1, round(length / every))
    k.wall("ashlar", a, b, z, z + 0.75, thick, step=0.8)
    for i in range(n):
        p = a + along * length * (i + 0.5) / n
        q = along * length / n * 0.31
        k.wall("ashlar", p - q, p + q, z + 0.75, z + 0.75 + tall, thick, step=0.8, solid=False, tint=k.tone(1.0, 0.1))
        k.block("ashlar", (*p, z + 0.8 + tall), (length / n * 0.68, thick + 0.12, 0.13), turn, k.tone(0.9))


def city_wall(name, preview):
    """A stretch of wall 10 m long, with a walk along the top."""
    k = Kit(70)
    k.wall("ashlar", (-5, 0), (5, 0), -1.5, 6.0, 1.7, step=0.8, bulge=0.05)
    k.wall("ashlar", (-5, -0.98), (5, -0.98), -1.5, 0.7, 0.3, step=0.8, top=lambda u: 0.7, tint=k.tone(0.85))
    k.block("ashlar", (0, -0.9, 5.9), (10.0, 0.35, 0.2), 0, k.tone(0.95))
    battlements(k, (-5, -0.62), (5, -0.62), 6.0, 0.45)
    k.finish(name, preview=preview)


def round_tower(k, x, y, r, low, high, mat="ashlar", slits=6, roof=False):
    n = max(24, round(r * 12))
    k.lathe(mat, (x, y, 0), [(low, r + 0.45), (0.3, r + 0.28), (1.3, r)] + [(z, r) for z in np.arange(2.2, high - 0.8, 0.9)] + [(high - 0.55, r), (high - 0.25, r + 0.3), (high, r + 0.3), (high, 0.0)], n, k.tone(1.0, 0.05), 0.002)
    for i in range(8):
        a = i * math.pi / 8
        k.solid((x, y, (low + high) / 2), (2 * r * math.cos(math.pi / 16), 2 * r * math.tan(math.pi / 16), high - low), a)
    m = round(math.tau * (r + 0.1) / 1.5)
    for i in range(m):
        a = math.tau * i / m
        c = vec(x + math.cos(a) * (r + 0.08), y + math.sin(a) * (r + 0.08), 0)
        k.block("ashlar", c + (0, 0, high + 0.35), (0.42, math.tau * r / m * 1.08, 0.7), a, k.tone(0.98))
        k.block("ashlar", c + (0, 0, high + 1.05), (0.42, 0.85, 0.8), a, k.tone(1.0, 0.1))
        k.block("ashlar", c + (0, 0, high + 1.5), (0.52, 0.93, 0.12), a, k.tone(0.9))
    for i in range(slits):
        a = math.tau * (i + 0.3) / slits
        z = low + (high - low) * (0.45 if i % 2 else 0.72)
        k.block("ashlar", (x + math.cos(a) * r, y + math.sin(a) * r, z), (0.12, 0.42, 1.35), a, k.tone(1.05))
        k.block("ashlar", (x + math.cos(a) * (r + 0.05), y + math.sin(a) * (r + 0.05), z), (0.08, 0.11, 1.05), a, 0.03, bevel=0.002)
    if roof:
        k.lathe("tiles", (x, y, high + 0.4), [(0.0, r - 0.05), (r * 0.9, r * 0.58), (r * 1.8, 0.16), (r * 2.05, 0.0)], n, k.tone(1.0), 0.004)
        k.beam([(x, y, high + 0.3 + r * 2.0), (x, y, high + 1.5 + r * 2.0)], 0.05, mat="iron", tint=0.12)


def tower(name, preview):
    k = Kit(71)
    round_tower(k, 0, 0, 2.7, -1.5, 8.6)
    k.finish(name, preview=preview)


def gatehouse(name, preview):
    """Two round towers with a vaulted passage between them."""
    k = Kit(72)
    r, gap = 2.6, 2.0
    for sx in (-1, 1):
        round_tower(k, sx * (gap + r - 0.2), -0.6, r, -1.5, 9.6)
        k.wall("ashlar", (sx * (gap + 1.2), 3.4), (sx * gap, 3.4), -1.0, 8.2, 0.6, step=0.8)
        k.wall("ashlar", (sx * gap, -2.2), (sx * gap, 3.7), -1.0, 3.0, 0.5, step=0.8)
        # Close the space between the tower and the rooms over the passage.
        k.wall("ashlar", (sx * (gap + 0.6), 3.4), (sx * (gap + 0.6), 0.5), -1.0, 8.2, 0.6, step=0.8)
    for y in (-1.9, 0.6, 3.2):
        k.arch("ashlar", (0, y, 2.6), gap - 0.25, 0.5, 0.8, stones=13)
    # Vault between the ribs, then the room above it.
    a = np.linspace(0, math.pi, 15)
    p = np.array([[(math.cos(t) * (gap - 0.12), y, 2.6 + math.sin(t) * (gap - 0.12)) for t in a] for y in np.linspace(-2.2, 3.5, 8)])
    k.grid("rubble", p, np.array([[(t * 0.9, y / 2) for t in a] for y in np.linspace(0, 5.7, 8)]), 0.8)
    face = lambda u: 8.0
    for y, (p0, p1) in ((-2.0, ((-gap - 0.6, -2.0), (gap + 0.6, -2.0))), (3.4, ((gap + 0.6, 3.4), (-gap - 0.6, 3.4)))):
        k.wall("ashlar", p0, p1, 4.7, 8.0, 0.6, [(gap + 0.35, gap + 0.85, 1.2, 2.4)], step=0.7)
        # Filling between the arch and the wall over it.
        for sx in (-1, 1):
            pts = np.array([[(sx * math.cos(t) * (gap + 0.2), y + (-0.28 if y < 0 else 0.28), h) for h in (2.6 + math.sin(t) * (gap + 0.2), 4.75)] for t in np.linspace(0, math.pi / 2, 8)])
            k.grid("ashlar", pts, pts[..., [0, 2]] / 3.0, k.tone(1.0), flip=(sx == 1) == (y < 0))
    k.solid((0, 0.7, 5.6), (2 * gap + 0.4, 6.0, 1.9))
    battlements(k, (-gap - 0.4, -2.0), (gap + 0.4, -2.0), 8.0, 0.5)
    k.block("ashlar", (0, 0.7, 7.9), (2 * gap + 1.2, 5.6, 0.3), 0, k.tone(0.7), solid=True)
    # Portcullis, drawn up, and the two leaves of the gate folded back.
    for x in np.linspace(-1.5, 1.5, 9):
        k.beam([(x, -1.35, 2.75), (x, -1.35, 5.0)], 0.085, tint=k.tone(0.6))
        k.lathe("iron", (x, -1.35, 2.55), [(0, 0.0), (0.24, 0.055)], 6, 0.14)
    for z in (3.1, 3.7, 4.3):
        k.beam([(-1.65, -1.35, z), (1.65, -1.35, z)], 0.085, tint=k.tone(0.6))
    for sx in (-1, 1):
        k.planks((sx * (gap - 0.36), 1.9, 1.62), 1.7, 3.2, math.pi / 2, 0.10)
    for sx in (-1, 1):
        # A banner on each tower: gold on red.
        x, y = sx * (gap + r - 0.2), -0.6 - r - 0.09
        p = np.array([[(x + u, y - 0.03 * math.sin(v * 3 + u * 5), 7.6 - v) for u in np.linspace(-0.55, 0.55, 7)] for v in np.linspace(0, 2.9, 14)])
        p[-1, ::2, 2] -= 0.25
        k.grid("cloth", p, np.array([[(u, v) for u in np.linspace(0, 1, 7)] for v in np.linspace(0, 2.9, 14)]), (0.62, 0.06, 0.05), flip=True)
        k.beam([(x - 0.7, y + 0.02, 7.62), (x + 0.7, y + 0.02, 7.62)], 0.06)
        k.beam([(x - 0.32, y - 0.06, 6.2), (x + 0.32, y - 0.06, 6.2)], 0.13, 0.02, up=(0, 1, 0), mat="cloth", tint=(1.3, 0.85, 0.2))
        k.beam([(x, y - 0.06, 5.5), (x, y - 0.06, 6.9)], 0.13, 0.02, up=(0, 1, 0), mat="cloth", tint=(1.3, 0.85, 0.2))
    k.spot("guard0", (-gap + 0.2, -3.6, 0))
    k.spot("guard1", (gap - 0.2, -3.6, 0))
    k.finish(name, preview=preview)


def keep(name, preview):
    """The king's great tower: square, Norman, with a hall at ground level."""
    k = Kit(73)
    w, d, high, floor = 7.5, 8.5, 15.0, 0.3
    door = 1.3
    tall = [(u, u + 0.9, 4.4, 6.9) for u in (3.2, 6.6, 10.0, 13.0)]
    upper = [(u, u + 0.7, 10.2, 12.0) for u in (3.2, 6.6, 10.0, 13.0)]
    t = 1.3
    k.wall("ashlar", (-w, -d), (w, -d), -1.0, high, t, [(w - door, w + door, 1.3, 5.0), (3.0, 3.9, 5.6, 8.0), (11.1, 12.0, 5.6, 8.0), (3.1, 3.8, 10.2, 12.0), (7.1, 7.9, 10.2, 12.0), (11.2, 11.9, 10.2, 12.0)], step=0.8, bulge=0.03)
    for a, b in (((w, -d), (w, d)), ((-w, d), (-w, -d))):
        k.wall("ashlar", a, b, -1.0, high, t, tall + upper, step=0.8, bulge=0.03)
        for h in tall:
            y = a[1] + (h[0] + 0.45) * (1 if b[1] > a[1] else -1)
            round_window(k, a[0], y, 3.4, 0.45, 2.05, t, math.pi / 2)
        for h in upper:
            y = a[1] + (h[0] + 0.35) * (1 if b[1] > a[1] else -1)
            round_window(k, a[0], y, 9.2, 0.35, 1.45, t, math.pi / 2)
    k.wall("ashlar", (w, d), (-w, d), -1.0, high, t, [(7.0, 8.0, 5.6, 9.0)], step=0.8, bulge=0.03)
    round_window(k, 0, d, 4.6, 0.5, 2.9, t)
    for x in (-4.05, 4.05):
        round_window(k, x, -d, 4.6, 0.45, 1.95, t)
    for x in (-4.05, 0, 4.05):
        round_window(k, x, -d, 9.2, 0.35, 1.45, t)
    # Flat buttresses and corner turrets that rise above the walls.
    for sx in (-1, 1):
        for sy in (-1, 1):
            x, y = sx * (w + 0.1), sy * (d + 0.1)
            for a, b in (((x - 1.35, y - 1.35), (x + 1.35, y - 1.35)), ((x + 1.35, y - 1.35), (x + 1.35, y + 1.35)), ((x + 1.35, y + 1.35), (x - 1.35, y + 1.35)), ((x - 1.35, y + 1.35), (x - 1.35, y - 1.35))):
                inside = abs((a[0] + b[0]) / 2) < w - 0.5 or abs((a[1] + b[1]) / 2) < d - 0.5
                k.wall("ashlar", a, b, high - 0.2 if inside else -1.0, high + 3.0, 0.3, step=1.0, solid=not inside)
                battlements(k, a, b, high + 3.0, 0.35, 0.95, 0.6)
            k.block("ashlar", (x, y, high + 2.95), (2.6, 2.6, 0.2), 0, k.tone(0.8))
        for y in (-2.8, 2.8):
            k.wall("ashlar", (sx * (w + 0.8), y - 0.7), (sx * (w + 0.8), y + 0.7), -1.0, high - 1.0, 0.35, step=1.0)
    for a, b in (((-w, -d - 0.45), (w, -d - 0.45)), ((w + 0.45, -d), (w + 0.45, d)), ((w, d + 0.45), (-w, d + 0.45)), ((-w - 0.45, d), (-w - 0.45, -d))):
        battlements(k, a, b, high, 0.45)
        along = unit2(np.array(b) - np.array(a))
        for i in range(int(np.linalg.norm(np.array(b) - np.array(a)) / 1.1)):
            p = np.array(a) + along * (0.6 + i * 1.1) + np.array((along[1], -along[0])) * 0.25
            k.block("ashlar", (*p, high - 0.18), (0.3, 0.3, 0.34), math.atan2(along[1], along[0]), k.tone(0.95))
    # Great door under a deep round arch.
    for i in range(4):
        r = door + 0.05 + 0.24 * i
        k.arch("ashlar", (0, -d - t / 2 - 0.1 + i * 0.12, 2.7), r, 0.25, 0.5, stones=13 + 2 * i)
        for sx in (-1, 1):
            if i % 2:
                k.lathe("ashlar", (sx * (r + 0.12), -d - t / 2 - 0.1 + i * 0.1, floor), [(0, 0.17), (0.15, 0.17), (0.2, 0.12), (2.0, 0.115), (2.1, 0.15), (2.4, 0.19)], 14)
            else:
                k.wall("ashlar", (sx * (r + 0.125) - 0.12, -d - t / 2 - 0.1 + i * 0.12), (sx * (r + 0.125) + 0.12, -d - t / 2 - 0.1 + i * 0.12), -0.5, 2.7, 0.5, solid=False)
    for sx in (-1, 1):
        k.planks((sx * (door + 0.12), -d + t / 2 + 0.72, floor + 1.55), 1.35, 3.1, math.pi / 2 + sx * 0.12, 0.09)
    ground_floor(k, w, d + 0.6, floor, "ashlar", (0.82, 0.76, 0.66))
    steps(k, 0, -d - t / 2 - 0.35, floor, 3.6, count=1)
    # The hall: columns, a timber ceiling, hangings, fire, tables and a throne.
    top = 8.2
    for x in (-3.6, 3.6):
        for y in (-4.5, -0.7, 3.1):
            k.lathe("ashlar", (x, y, floor), [(0, 0.62), (0.22, 0.62), (0.34, 0.44)] + [(z, 0.42) for z in (1.4, 2.6, 3.8, 5.0)] + [(5.1, 0.5), (5.6, 0.72), (5.8, 0.72), (5.8, 0.0)], 18, k.tone(1.05))
            k.solid((x, y, floor + 2.9), (0.85, 0.85, 5.8))
        for y in (-2.6, 1.2):
            k.arch("ashlar", (x, y, floor + 5.75), 1.45, 0.45, 0.6, math.pi / 2, stones=11)
        k.beam([(x, -d, top - 0.35), (x, d, top - 0.35)], 0.4, 0.45)
    for y in np.arange(-d + 0.9, d, 1.25):
        k.beam([(-w, y, top), (w, y, top)], 0.3, 0.34, tint=k.tone(0.8))
    for i in range(20):
        k.block("oak", (-w + (i + 0.5) * 2 * w / 20, 0, top + 0.22), (2 * w / 20 - 0.01, 2 * d, 0.07), 0, k.tone(0.7))
    k.block("ashlar", (0, 0, high - 0.35), (2 * w, 2 * d, 0.3), 0, 0.6, solid=True)
    # Dais with the throne.
    for i, (dx, dy) in enumerate(((3.2, 2.6), (2.5, 1.9))):
        k.block("ashlar", (0, d - t / 2 - dy / 2, floor + 0.11 + 0.22 * i), (2 * dx, dy, 0.22), 0, k.tone(0.95), solid=True)
    z, y = floor + 0.44, d - t / 2 - 0.85
    k.block("oak", (0, y, z + 0.52), (1.0, 0.75, 0.12), 0, k.tone(1.0))
    k.block("cloth", (0, y - 0.02, z + 0.61), (0.82, 0.62, 0.10), 0, (0.62, 0.06, 0.05))
    k.block("oak", (0, y + 0.36, z + 1.15), (1.0, 0.12, 1.5), 0, k.tone(0.9))
    k.arch("oak", (0, y + 0.36, z + 1.88), 0.28, 0.22, 0.12, stones=5)
    for sx in (-1, 1):
        k.block("oak", (sx * 0.46, y, z + 0.72), (0.10, 0.75, 0.09), 0, k.tone(1.0))
        for yy in (y - 0.32, y + 0.36):
            k.beam([(sx * 0.46, yy, z), (sx * 0.46, yy, z + (0.75 if yy < y else 2.05))], 0.12, tint=k.tone(0.9))
            k.lump("iron", (sx * 0.46, yy, z + (0.82 if yy < y else 2.12)), (0.14, 0.14, 0.14), (1.1, 0.75, 0.25), 0.0)
    k.solid((0, y, z + 0.6), (1.1, 0.9, 1.2))
    k.spot("throne", (0, y - 1.0, z))
    k.spot("seat", (0, y - 0.05, z + 0.67))
    k.block("cloth", (0, -1.2, floor + 0.012), (1.7, 11.6, 0.02), 0, (0.50, 0.05, 0.045), bevel=0.001)
    for sx in (-1, 1):
        table(k, sx * 2.0, 0.2, floor, 5.0, 0.95)
        k.spot(f"table{(sx + 1) // 2}", (sx * 2.0, 0.2, floor + 0.80))
        bench(k, sx * 2.75, 0.2, floor, 4.6, face=-sx)
        for y in (-2.6, 1.2, 5.0):
            x = sx * (w - t / 2 - 0.05)
            p = np.array([[(x, y + u + 0.0, 6.4 - v) for u in np.linspace(-0.8, 0.8, 9)] for v in np.linspace(0, 3.0, 12)])
            p[..., 0] -= sx * (0.04 + 0.04 * np.sin(np.linspace(-0.8, 0.8, 9) * 9))[None]
            shade = (0.55, 0.06, 0.05) if y != 1.2 else (0.10, 0.14, 0.42)
            k.grid("cloth", p, np.array([[(u, v) for u in np.linspace(0, 1.6, 9)] for v in np.linspace(0, 3, 12)]), shade, flip=sx == -1)
        # Iron baskets for fire.
        k.beam([(sx * 1.9, 4.6, floor), (sx * 1.9, 4.6, floor + 1.2)], 0.07, mat="iron", tint=0.12)
        k.lathe("iron", (sx * 1.9, 4.6, floor + 1.15), [(0, 0.05), (0.05, 0.2), (0.28, 0.27)], 10, 0.12)
        k.solid((sx * 1.9, 4.6, floor + 0.7), (0.4, 0.4, 1.4))
        k.spot(f"fire{(sx + 1) // 2}", (sx * 1.9, 4.6, floor + 1.28))
        k.spot(f"guard{(sx + 1) // 2}", (sx * 2.9, 5.6, floor))
    k.finish(name, preview=preview)


def unit2(v):
    return v / np.linalg.norm(v)


# ------------------------------------------------------------------ small things


def simple(seed, build, ground=True):
    def make(name, preview):
        k = Kit(seed)
        build(k)
        k.finish(name, ground=ground, preview=preview)
    return make


def well(k):
    for i in range(3):
        n = 11
        for j in range(n):
            a = math.tau * (j + 0.5 * (i % 2)) / n
            k.block("ashlar", (math.cos(a) * 0.86, math.sin(a) * 0.86, 0.10 + i * 0.29), (0.34, 0.50, 0.28), a, k.tone(0.95, 0.2), rough=0.02, bevel=0.03)
    k.lathe("ashlar", (0, 0, 0.82), [(-0.02, 0.70), (0.0, 0.66), (0.09, 0.66), (0.11, 0.72), (0.11, 1.04), (0.08, 1.08), (-0.02, 1.08)][::-1], 22, k.tone(0.9))
    k.lathe("rock", (0, 0, 0.3), [(0, 0.7), (0.001, 0)], 20, (0.02, 0.03, 0.04))
    k.solid((0, 0, 0.45), (1.7, 1.7, 0.95), 0.4)
    for sx in (-1, 1):
        k.beam([(sx * 1.05, 0, -0.2), (sx * 1.05, 0, 2.15)], 0.17, solid=True)
        k.beam([(sx * 1.05, -0.62, 2.1), (sx * 1.05, 0.62, 2.1)], 0.12)
    k.beam([(-1.25, 0, 1.6), (1.35, 0, 1.6)], 0.17, bevel=0.29)
    k.beam([(1.35, 0, 1.6), (1.35, 0, 1.25), (1.6, 0, 1.25)], 0.05, mat="iron", tint=0.14)
    k.beam([(0.1, 0.08, 1.6), (0.1, 0.09, 0.98)], 0.03, mat="cloth", tint=(0.6, 0.5, 0.35))
    k.lathe("oak", (0.1, 0.09, 0.98), [(-0.30, 0.0), (-0.30, 0.13), (0, 0.17), (0, 0.15), (-0.25, 0.12)], 14, k.tone(1.1))
    k.roof("tiles", 1.5, -1.25, 1.25, 2.15, 0.75, over=0.2, ends=0.1, sag=0.02, rafters=False)


def cart(k):
    tip = 0.13
    lift = lambda y: 0.82 - y * math.tan(tip)
    for i in range(6):
        x = -0.6 + 0.24 * i
        k.beam([(x, -1.25, lift(-1.25)), (x, 1.2, lift(1.2))], 0.225, 0.05, tint=k.tone(1.0))
    k.solid((0, 0, 0.82), (1.4, 2.5, 0.15), 0, (-tip, 0))
    for sx in (-1, 1):
        k.beam([(sx * 0.62, -3.1, 0.35), (sx * 0.62, -1.4, lift(-1.4) - 0.1), (sx * 0.62, 1.25, lift(1.25) - 0.1)], 0.10, 0.12)
        for z in (0.2, 0.38):
            k.beam([(sx * 0.70, -1.2, lift(-1.2) + z), (sx * 0.70, 1.2, lift(1.2) + z)], 0.05, 0.13)
        for y in (-1.1, 0, 1.1):
            k.beam([(sx * 0.68, y, lift(y) - 0.05), (sx * 0.76, y, lift(y) + 0.48)], 0.06)
        wheel(k, sx * 0.92, 0, 0.62)
        k.solid((sx * 0.92, 0, 0.62), (0.14, 1.2, 1.2))
        k.solid((sx * 0.72, 0, 1.0), (0.1, 2.4, 0.5), 0, (-tip, 0))
    k.beam([(-1.05, 0, 0.62), (1.05, 0, 0.62)], 0.11)
    for i in range(4):
        k.lump("cloth", (k.rng.uniform(-0.35, 0.35), -0.8 + i * 0.5, 1.08), (0.5, 0.6, 0.42), np.array((0.62, 0.52, 0.36)) * k.rng.uniform(0.8, 1.1), 0.08)


def wheel(k, x, y, r):
    for i in range(6):
        a = math.tau * np.linspace(i / 6 + 0.004, (i + 1) / 6 - 0.004, 5)
        k.beam([(x, y + math.cos(t) * (r - 0.05), r + math.sin(t) * (r - 0.05)) for t in a], 0.085, 0.10, up=(1, 0, 0), tint=k.tone(0.9), rough=0.004)
    for i in range(12):
        a = math.tau * i / 12
        k.beam([(x, y + math.cos(a) * 0.08, r + math.sin(a) * 0.08), (x, y + math.cos(a) * (r - 0.09), r + math.sin(a) * (r - 0.09))], 0.045, tint=k.tone(0.95), rough=0.004)
    k.beam([(x - 0.13, y, r), (x + 0.13, y, r)], 0.2, bevel=0.29)


def hurdle(k):
    """Woven hazel fencing, 2.4 m to a length."""
    n = 9
    xs = np.linspace(-1.15, 1.15, n)
    for x in xs:
        k.beam([(x, 0, -0.25), (x + k.rng.normal() * 0.02, k.rng.normal() * 0.02, 1.12 + k.rng.uniform(-0.05, 0.14))], 0.042, tint=k.tone(1.0), rough=0.03, bevel=0.29)
    for i in range(23):
        z = 0.05 + i * 0.044
        wave = [(x, 0.032 * (1 if (j + i) % 2 else -1), z + k.rng.normal() * 0.004) for j, x in enumerate(np.linspace(-1.2, 1.2, n))]
        k.beam(wave, 0.030, tint=k.tone(1.0, 0.25), rough=0.02, bevel=0.29)
    k.solid((0, 0, 0.45), (2.4, 0.14, 1.3))


def stakes(k):
    """A stretch of palisade, 4 m long: split trunks, axe-pointed."""
    for i in range(16):
        x = -1.95 + i * 0.26
        r = k.rng.uniform(0.115, 0.145)
        tall = k.rng.uniform(2.3, 2.75)
        k.lathe("oak", (x, k.rng.normal() * 0.03, 0), [(-0.5, r), (0.5, r * 1.02), (1.4, r * 0.97), (tall - 0.38, r * 0.93), (tall, 0.012)], 9, k.tone(0.85, 0.2), 0.03)
    for z in (0.8, 1.7):
        k.beam([(-2.0, 0.17, z), (2.0, 0.17, z)], 0.10)
    k.solid((0, 0, 1.0), (4.1, 0.35, 3.0))


def tent(k):
    peak, w, d = 2.05, 1.45, 1.6
    rows, cols = np.linspace(0, 1, 9), np.linspace(-d, d, 12)
    for sx in (-1, 1):
        for flip, off in ((sx == 1, 0.006), (sx == -1, -0.006)):
            p = np.array([[(sx * (w * (1 - t) + 0.10 * math.sin(t * math.pi) * -1 + off), y, peak * t - 0.09 * math.sin((y + d) / (2 * d) * math.pi) * t) for y in cols] for t in rows])
            k.grid("cloth", p, np.array([[(y, t * 2.4) for y in cols] for t in rows]), np.array((0.62, 0.54, 0.38)) * (1 if off > 0 else 0.5), flip=not flip)
        k.solid((sx * w / 2, 0, peak / 2), (math.hypot(w, peak), 2 * d, 0.06), 0, (0, sx * math.atan2(peak, w)))
        for y in (-1.3, 0, 1.3):
            k.beam([(sx * w * 0.98, y, 0.05), (sx * (w + 0.65), y, 0.0)], 0.015, mat="cloth", tint=(0.6, 0.5, 0.35))
            k.beam([(sx * (w + 0.65), y, -0.1), (sx * (w + 0.72), y, 0.14)], 0.04)
    k.gable("cloth", (w * 0.98, d - 0.03), (-w * 0.98, d - 0.03), 0, peak, 0.02, (0.55, 0.47, 0.33))
    for y in (-d, d):
        k.beam([(0, y, -0.2), (0, y, peak + 0.16)], 0.08)
    k.beam([(0, -d - 0.15, peak + 0.01), (0, d + 0.15, peak + 0.01)], 0.07)
    k.lump("cloth", (0, 0.2, 0.08), (0.85, 1.9, 0.2), (0.35, 0.28, 0.20), 0.07)
    k.lump("cloth", (0, 1.0, 0.16), (0.6, 0.32, 0.18), (0.55, 0.45, 0.32), 0.07)
    k.spot("bed", (0, 0.2, 0.18))


def crate(k):
    s = 0.62
    for side in range(4):
        spin = rotation((0, 0, side * math.pi / 2))
        for i in range(4):
            c = spin @ vec((i - 1.5) * s / 4, -s / 2, 0) + (0, 0, s / 2)
            k.block("oak", c, (s / 4 - 0.008, 0.03, s - 0.02), side * math.pi / 2, k.tone(1.05, 0.2), rough=0.008, bevel=0.005)
        for z in (0.07, s - 0.07):
            k.block("oak", spin @ vec(0, -s / 2 - 0.028, 0) + (0, 0, z), (s + 0.08, 0.03, 0.09), side * math.pi / 2, k.tone(0.9), bevel=0.005)
    for i in range(4):
        k.block("oak", ((i - 1.5) * s / 4, 0, s), (s / 4 - 0.008, s, 0.03), 0, k.tone(1.05, 0.2), bevel=0.005)
    k.solid((0, 0, s / 2), (s + 0.05, s + 0.05, s))


def chest(k):
    w, d, h = 0.95, 0.52, 0.42
    for y in (-d / 2, d / 2):
        for i in range(2):
            k.block("oak", (0, y, 0.06 + h * (i + 0.5) / 2), (w, 0.045, h / 2 - 0.006), 0, k.tone(0.85), rough=0.008)
    for x in (-w / 2, w / 2):
        k.block("oak", (x, 0, 0.06 + h / 2), (0.05, d, h), 0, k.tone(0.8), rough=0.008)
    a = np.linspace(0, math.pi, 9)
    lid = lambda x, r: np.stack([np.full(9, x), np.cos(a) * d / 2 * r, 0.06 + h + np.sin(a) * 0.17 * r], -1)
    p = np.array([lid(x, 1.05) for x in np.linspace(-w / 2 - 0.03, w / 2 + 0.03, 5)])
    k.grid("oak", p, np.array([[(t * 0.2, x) for t in a] for x in np.linspace(0, 1, 5)]), k.tone(0.8), flip=False)
    for x, flip in ((-w / 2 - 0.03, True), (w / 2 + 0.03, False)):
        k.grid("oak", np.stack([np.repeat(vec(x, 0, 0.06 + h)[None], 9, 0), lid(x, 1.05)]), np.zeros((2, 9, 2)), k.tone(0.7), flip=not flip)
    for x in (-0.33, 0, 0.33):
        p = np.array([lid(x + e, 1.09) for e in (-0.035, 0.035)])
        k.grid("iron", p, np.zeros((2, 9, 2)), 0.14)
        for y in (-1, 1):
            k.block("iron", (x, y * (d / 2 + 0.03), 0.06 + h / 2), (0.07, 0.012, h), 0, 0.14, bevel=0.002)
    k.block("iron", (0, -d / 2 - 0.045, 0.06 + h - 0.05), (0.14, 0.03, 0.17), 0, 0.22)
    k.solid((0, 0, 0.32), (w, d, 0.64))


def hay(k):
    profile = [(-0.1, 1.15), (0.3, 1.32), (0.8, 1.38), (1.3, 1.22), (1.75, 0.92), (2.15, 0.5), (2.4, 0.12), (2.42, 0.0)]
    k.lathe("thatch", (0, 0, 0), profile, 26, (1.25, 1.15, 0.85), 0.03)
    k.beam([(0, 0, 2.2), (0.03, 0, 2.95)], 0.07)
    for _ in range(260):
        a = k.rng.random() * math.tau
        i = k.rng.integers(5)
        t = k.rng.random()
        z = profile[i][0] * (1 - t) + profile[i + 1][0] * t
        r = profile[i][1] * (1 - t) + profile[i + 1][1] * t
        k.beam([(math.cos(a) * r, math.sin(a) * r, max(z, 0.05)), (math.cos(a + k.rng.normal() * 0.1) * (r + 0.14), math.sin(a) * (r + 0.14), max(0.02, z - 0.35))], 0.012, mat="straw", tint=np.array((0.62, 0.50, 0.30)) * k.rng.uniform(0.5, 1.1))
    k.solid((0, 0, 0.9), (2.0, 2.0, 2.2), 0.4)


def fire_pit(k):
    for i in range(11):
        a = math.tau * i / 11
        s = k.rng.uniform(0.2, 0.32)
        k.lump("rock", (math.cos(a) * 0.56, math.sin(a) * 0.56, 0.05), (s, s * 0.9, s * 0.8), k.tone(0.65), 0.12)
    k.lump("rock", (0, 0, -0.02), (0.95, 0.95, 0.10), 0.12, 0.1)
    for i in range(5):
        a = i * math.tau / 5 + 0.3
        k.beam([(math.cos(a) * 0.42, math.sin(a) * 0.42, 0.05), (-math.cos(a) * 0.06, -math.sin(a) * 0.06, 0.32)], 0.10, tint=k.tone(0.22), rough=0.04, bevel=0.25)


def log_seat(k):
    k.beam([(-0.95, 0, 0.21), (0.95, 0, 0.21)], 0.42, 0.42, tint=k.tone(0.8), rough=0.03, bevel=0.27, solid=True)
    for x in (-0.45, 0.45):
        k.spot("seat", (x, 0, 0.42), math.pi)


def grave(k):
    """A sunken mound with a leaning cross at its head."""
    k.lump("rock", (0, 0, -0.02), (0.85, 1.95, 0.34), (0.30, 0.24, 0.17), 0.12)
    for i in range(9):
        a = math.tau * i / 9
        s = k.rng.uniform(0.12, 0.2)
        k.lump("rock", (math.cos(a) * 0.46, math.sin(a) * 1.0, 0.03), (s, s, s * 0.7), k.tone(0.8), 0.12)
    k.beam([(0, 1.12, -0.3), (0.07, 1.16, 1.15)], 0.16, 0.10, up=(0, 1, 0), mat="ashlar", tint=k.tone(0.75), rough=0.03, solid=True)
    k.beam([(-0.27, 1.15, 0.80), (0.38, 1.15, 0.86)], 0.15, 0.10, mat="ashlar", tint=k.tone(0.75), rough=0.03)


def menhir(k):
    """A standing stone, older than anybody's prayers."""
    k.lathe("rock", (0, 0, -0.4), [(0, 0.44), (0.5, 0.42), (1.2, 0.36), (1.9, 0.31), (2.3, 0.20), (2.42, 0.02)], 9, (0.74, 0.78, 0.70), 0.07)
    k.solid((0, 0, 0.9), (0.62, 0.62, 2.2))
    for i in range(4):
        s = k.rng.uniform(0.15, 0.3)
        a = k.rng.random() * math.tau
        k.lump("rock", (math.cos(a) * 0.55, math.sin(a) * 0.55, 0.02), (s, s, s * 0.7), k.tone(0.8), 0.12)


def stall(k):
    """A market stall under striped cloth."""
    for i in range(4):
        k.block("oak", (0, -0.3 + i * 0.2, 0.92), (2.3, 0.19, 0.05), 0, k.tone(1.0))
    k.wall("oak", (-1.1, -0.36), (1.1, -0.36), 0.0, 0.9, 0.05, tint=k.tone(0.9))
    k.solid((0, 0, 0.47), (2.3, 0.85, 0.95))
    for x in (-1.15, 1.15):
        k.beam([(x, -0.75, -0.1), (x, -0.75, 2.15)], 0.09, solid=True)
        k.beam([(x, 0.75, -0.1), (x, 0.75, 2.6)], 0.09, solid=True)
    k.beam([(-1.3, -0.75, 2.15), (1.3, -0.75, 2.15)], 0.07)
    k.beam([(-1.3, 0.75, 2.6), (1.3, 0.75, 2.6)], 0.07)
    for i in range(8):
        xs = np.linspace(-1.36 + 0.34 * i, -1.36 + 0.34 * (i + 1), 3)
        ys = np.linspace(-1.05, 0.85, 8)
        p = np.array([[(x, y, 2.15 + (y + 0.75) * 0.30 - 0.09 * math.sin((y + 0.75) / 1.5 * math.pi) * (abs(y) < 0.75) + 0.03) for x in xs] for y in ys])
        color = (0.60, 0.10, 0.07) if i % 2 else (0.82, 0.74, 0.56)
        for flip, o in ((False, 0.004), (True, -0.004)):
            k.grid("cloth", p + (0, 0, o), np.array([[(x, y) for x in xs] for y in ys]), np.array(color) * (1 if not flip else 0.6), flip=flip)
    k.spot("goods", (0, 0.0, 0.97))
    k.spot("seller", (0, 1.1, 0))


def boat(k):
    """A small fishing boat, pulled up and leaning over."""
    n = 15
    ts = np.linspace(-1, 1, n)
    side = np.linspace(0, 1, 7)
    for sx in (-1, 1):
        for inside in (0, 1):
            rows = []
            for t in ts:
                wide = 0.95 * (1 - abs(t) ** 2.6) + 0.03
                keel = 0.55 * abs(t) ** 3
                rim = 0.80 + 0.42 * t * t
                rows.append([(sx * wide * math.sin(s * math.pi / 2) ** 0.8 * (1 - 0.05 * inside), t * 2.5, keel + (rim - keel) * s**1.6 + 0.03 * inside) for s in side])
            p = np.array(rows)
            # Overlapping planks show as steps.
            p[..., 0] += sx * 0.018 * (np.arange(7) % 2) * (1 - inside)
            uv = np.array([[(s * 1.0, t * 2.1) for s in side] for t in ts])
            k.grid("oak", p, uv, k.tone(0.8 if inside else 0.95), flip=(sx == 1) == bool(inside))
        k.beam([(sx * (0.95 * (1 - abs(t) ** 2.6) + 0.05), t * 2.5, 0.81 + 0.42 * t * t) for t in ts], 0.07, 0.09, rough=0.004)
    for y in (-1.1, 0.0, 1.1):
        k.block("oak", (0, y, 0.55), (1.6, 0.24, 0.045), 0, k.tone(1.05))
    k.beam([(0.2, -1.6, 0.72), (0.45, 1.7, 0.75)], 0.05)
    k.lump("cloth", (-0.2, -0.5, 0.4), (0.8, 0.7, 0.35), (0.35, 0.33, 0.26), 0.2)
    k.solid((0, 0, 0.5), (1.6, 4.2, 1.0))


def sailboat(k):
    """Big enough for a few people and a sail. The bow is at -Y, and the water
    reaches up to z = 0.42."""
    ts, side = np.linspace(-1, 1, 21), np.linspace(0, 1, 9)
    wide = lambda t: 1.15 * (1 - abs(t) ** 2.8) + 0.03
    rim = lambda t: 1.05 + 0.62 * t * t * (1.25 if t < 0 else 0.8)
    for sx in (-1, 1):
        shell, uv = [], np.array([[(s * 1.3, t * 2.9) for s in side] for t in ts])
        for inside in (0, 1):
            p = np.array([[(sx * wide(t) * math.sin(s * math.pi / 2) ** 0.75 * (1 - 0.05 * inside), t * 3.4, 0.62 * abs(t) ** 3 + (rim(t) - 0.62 * abs(t) ** 3) * s**1.6 + 0.04 * inside) for s in side] for t in ts])
            p[..., 0] += sx * 0.022 * (np.arange(9) % 2) * (1 - inside)
            shell.append(p)
        # Out and in again, so that it is known which side is which.
        outer, inner = shell
        k.grid("oak", np.concatenate([outer, inner[:, ::-1], outer[:, :1]], 1), np.concatenate([uv, uv[:, ::-1], uv[:, :1]], 1), k.tone(0.72))
        k.beam([(sx * (wide(t) + 0.05), t * 3.4, rim(t) + 0.01) for t in ts], 0.09, 0.11, rough=0.004)
        k.beam([(sx * 0.72, -1.7, 0.86), (sx * 0.80, 1.5, 0.90)], 0.055)
    k.beam([(0, -3.25, 0.5), (0, -3.52, 1.35), (0, -3.58, 1.78)], 0.13, rough=0.01)
    k.beam([(0, 3.25, 0.5), (0, 3.48, 1.3), (0, 3.50, 1.62)], 0.13, rough=0.01)
    # A floor of loose boards, and benches.
    # The sea must not show inside, so it lies above that and fills the hull.
    floor = 0.53

    def room(t):
        keel = 0.62 * abs(t) ** 3 + 0.04
        s = max(floor - 0.03 - keel, 0) / (rim(t) - keel)
        return wide(t) * 0.95 * math.sin(min(s, 1) ** (1 / 1.6) * math.pi / 2) ** 0.75

    # Dark wood underneath, so that no water shows between the boards.
    under = []
    for t in ts:
        w = room(t) * 1.025
        under.append([(x, t * 3.4, z) for x, z in ((-w, 0.495), (w, 0.495), (w, 0.475), (-w, 0.475), (-w, 0.495))])
    under = np.array(under)
    k.grid("oak", under, under[..., :2], 0.3)
    for i in range(-5, 6):
        inside = [t for t in np.linspace(-1, 1, 201) if room(t) > abs(i) * 0.19 + 0.05]
        if inside:
            a, b = inside[0] * 3.4, inside[-1] * 3.4
            k.block("oak", (i * 0.19, (a + b) / 2, floor), (0.187, b - a, 0.035), 0, k.tone(0.95, 0.2), rough=0.004)
    for y in (-1.75, -0.55, 0.95, 2.35):
        k.block("oak", (0, y, 0.74), (wide(y / 3.4) * 1.78, 0.30, 0.05), 0, k.tone(1.05), rough=0.008)
    # Mast, yard and a square sail, half full of wind.
    k.beam([(0, -0.35, 0.3), (0.01, -0.33, 5.3)], 0.15, bevel=0.3, rough=0.01)
    k.beam([(-1.75, -0.47, 4.75), (0, -0.50, 4.82), (1.75, -0.47, 4.75)], 0.10, bevel=0.3)
    us, vs = np.linspace(-1, 1, 15), np.linspace(0, 1, 13)
    sheets = []
    for off in (0.006, -0.006):
        p = np.array([[(u * (1.65 + 0.10 * v), -0.55 - 0.72 * math.sin(v * math.pi * 0.86) * (1 - 0.55 * u * u) + off, 4.74 - 2.85 * v + 0.10 * v * u * u) for u in us] for v in vs])
        # Plain canvas, patched once and stained at the foot.
        dirt = np.array([[np.array((0.80, 0.70, 0.52)) * (1 - 0.28 * v * v) * (0.82 if i in (9, 10) and 4 <= j <= 6 else 1) for i in range(15)] for j, v in enumerate(vs)])
        sheets.append(np.concatenate([p, np.array([[(u * 1.6, v * 2.8) for u in us] for v in vs]), dirt], -1))
    front, back = sheets
    both = np.concatenate([front, back[:, ::-1], front[:, :1]], 1)
    k.grid("cloth", both[..., :3], both[..., 3:5], both[..., 5:])
    for sx in (-1, 1):
        k.beam([(sx * 0.02, -0.33, 5.1), (sx * 1.12, 0.55, 1.08)], 0.018, mat="cloth", tint=(0.55, 0.45, 0.3))
        k.beam([(sx * 1.74, -0.62, 1.92), (sx * 1.02, 1.5, 1.10)], 0.016, mat="cloth", tint=(0.55, 0.45, 0.3))
    k.beam([(0, -0.33, 5.2), (0, -3.54, 1.74)], 0.018, mat="cloth", tint=(0.55, 0.45, 0.3))
    # The steering oar, on the right as it should be.
    k.beam([(-0.42, 2.45, 1.52), (-0.98, 3.0, 1.0), (-1.22, 3.25, 0.1)], 0.07)
    k.block("oak", (-1.25, 3.3, -0.05), (0.05, 0.36, 0.85), 0, k.tone(0.9), rough=0.01)
    k.lump("cloth", (0.30, -1.25, 0.60), (0.55, 0.5, 0.32), (0.45, 0.36, 0.24), 0.12)
    barrel_at(k, -0.4, -2.3, 0.42)
    for sx in (-1, 1):
        k.solid((sx * 0.98, 0, 0.72), (0.16, 4.6, 0.72))
    k.solid((0, -2.75, 0.8), (1.2, 0.9, 0.9))
    k.solid((0, 3.0, 0.8), (1.0, 0.5, 0.9))
    k.solid((0, 0, 0.47), (1.9, 5.4, 0.14))
    k.spot("helm", (0, 2.35, 0.78))
    for i, (x, y) in enumerate(((-0.45, 0.95), (0.45, 0.95), (0.4, -0.55))):
        k.spot(f"bench{i}", (x, y, 0.78))


def wreck(k):
    """What the sea left of a ship: a keel, ribs and some planks."""
    k.beam([(0, -5.2, 0.9), (0.02, -4.0, 0.16), (0, 0, 0.05), (0, 3.6, 0.10)], 0.30, 0.34, rough=0.03, solid=True)
    ribs = {}
    for i, y in enumerate(np.arange(-4.0, 3.6, 0.72)):
        wide = 1.75 * (1 - abs(y / 5.6) ** 2.4)
        for sx in (-1, 1):
            # One side has mostly gone.
            tall = (0.95 if sx < 0 else 0.42) * (0.75 + 0.5 * k.rng.random())
            line = [(sx * wide * math.sin(s * math.pi / 2) ** 0.8, y + 0.05 * sx, 0.12 + 2.3 * s**1.7) for s in np.linspace(0, tall, 6)]
            ribs[(sx, i)] = line
            k.beam(line, 0.13, 0.17, up=(0, 1, 0), rough=0.02, tint=k.tone(0.72, 0.2), solid=(i % 2 == 0))
    for row, (first, last) in enumerate(((0, 9), (0, 8), (1, 7), (0, 5), (2, 6))):
        t = 0.24 + row * 0.13
        line = []
        for i in range(first, last + 1):
            y = -4.0 + i * 0.72
            wide = 1.80 * (1 - abs(y / 5.6) ** 2.4)
            line.append((-wide * math.sin(t * math.pi / 2) ** 0.8 - 0.07, y, 0.12 + 2.3 * t**1.7))
        k.beam(line, 0.045, 0.27, up=(0, 0, 1), rough=0.02, tint=k.tone(0.70, 0.25))
    for x, y, turn, long in ((1.9, 1.0, 0.5, 2.2), (2.4, -1.4, -0.3, 1.7), (0.7, 4.3, 1.2, 1.9), (-2.6, -2.8, 0.9, 1.4)):
        k.block("oak", (x, y, 0.05), (0.26, long, 0.05), turn, k.tone(0.7, 0.2), tilt=(0.05, 0.04), rough=0.02)
    k.beam([(1.0, -3.6, 0.35), (2.2, 0.4, 0.20), (3.4, 4.0, 0.12)], 0.20, bevel=0.3, tint=k.tone(0.75), rough=0.02, solid=True)
    k.lump("cloth", (1.7, 2.2, 0.12), (1.6, 1.0, 0.22), (0.50, 0.44, 0.34), 0.2)
    k.solid((-1.35, -0.6, 0.55), (0.3, 5.0, 1.1))


def jetty(k):
    """A landing stage, 8 m out over the water, towards -Y."""
    for y in np.arange(-7.6, 0.6, 1.9):
        for x in (-0.95, 0.95):
            k.beam([(x, y, -3.0), (x, y, 1.0 if int(y * 10) % 2 else 0.62)], 0.2, bevel=0.25, rough=0.02)
        k.beam([(-1.15, y, 0.34), (1.15, y, 0.34)], 0.16)
    for i in range(36):
        y = -7.9 + i * 0.235
        if i in (9, 23):
            continue
        k.block("oak", (k.rng.normal() * 0.03, y, 0.46), (2.1, 0.215, 0.055), k.rng.normal() * 0.012, k.tone(1.05, 0.2), rough=0.01)
    k.solid((0, -3.7, 0.40), (2.1, 8.5, 0.18))


def signpost(k):
    k.beam([(0, 0, -0.4), (0.03, 0, 2.5)], 0.14, solid=True, rough=0.03)
    for z, turn, side in ((2.15, 0.15, 1), (1.85, -0.2, -1)):
        spin = rotation((0, 0, turn))
        c = vec(0, 0, z) + spin @ vec(side * 0.42, -0.09, 0)
        k.block("oak", c, (0.95, 0.04, 0.2), turn, k.tone(1.15), rough=0.01)
        k.block("oak", c + spin @ vec(side * 0.5, 0, 0), (0.14, 0.04, 0.14), turn, k.tone(1.15), tilt=(0, math.pi / 4))


def shrine(k):
    """A stone cross by the road."""
    for i, s in enumerate((1.5, 1.05)):
        k.block("ashlar", (0, 0, 0.12 + i * 0.26), (s, s, 0.27), 0, k.tone(0.9), rough=0.02, bevel=0.03, solid=True)
    k.beam([(0, 0, 0.5), (0, 0, 2.6)], 0.30, 0.24, up=(0, 1, 0), mat="ashlar", tint=k.tone(0.95), solid=True)
    k.beam([(-0.55, 0, 2.05), (0.55, 0, 2.05)], 0.26, 0.24, mat="ashlar", tint=k.tone(0.95))


def bridge(k):
    """A wooden bridge over the river, 23 m along Y, with its ends on the banks."""
    half = 11.5
    top = lambda y: 0.12 + 1.15 * (1 - (y / half) ** 2)
    ys = np.linspace(-half, half, 13)
    for x in (-1.15, 1.15):
        for a, b in zip(ys, ys[1:]):
            k.beam([(x, a, top(a) - 0.16), (x, b, top(b) - 0.16)], 0.20, 0.26, rough=0.01)
    for y in (-6.6, -2.2, 2.2, 6.6):
        for x in (-1.2, 1.2):
            k.beam([(x * 1.12, y, -4.2), (x, y, top(y) - 0.2)], 0.26, bevel=0.25, rough=0.02, tint=k.tone(0.8))
        k.beam([(-1.5, y, top(y) - 0.38), (1.5, y, top(y) - 0.38)], 0.22)
        k.beam([(-1.3, y, -1.6), (1.2, y, top(y) - 0.6)], 0.13, tint=k.tone(0.85))
    n = 74
    for i in range(n):
        y = -half + (i + 0.5) * 2 * half / n
        k.block("oak", (k.rng.normal() * 0.03, y, top(y)), (2.75, 0.285, 0.07), k.rng.normal() * 0.012, k.tone(1.05, 0.2), tilt=(math.atan(-2.3 * y / half**2), 0), rough=0.01)
    for a, b in zip(ys, ys[1:]):
        m, tilt = (a + b) / 2, math.atan2(top(b) - top(a), b - a)
        k.solid((0, m, (top(a) + top(b)) / 2 - 0.06), (2.75, math.hypot(b - a, top(b) - top(a)) + 0.04, 0.2), 0, (tilt, 0))
        for x in (-1.3, 1.3):
            k.beam([(x, a, top(a) + 0.95), (x, b, top(b) + 0.95)], 0.10, 0.12, rough=0.01)
            k.beam([(x, a, top(a) + 0.5), (x, b, top(b) + 0.5)], 0.07, rough=0.01)
            k.solid((x, m, (top(a) + top(b)) / 2 + 0.5), (0.12, b - a, 1.0), 0, (tilt, 0))
    for y in ys:
        for x in (-1.3, 1.3):
            k.beam([(x, y, top(y) - 0.3), (x, y, top(y) + 1.08)], 0.13, rough=0.01)


def mine(k):
    """The way into a mine: a hole in the rock, held open by timber."""
    grey = (0.80, 0.80, 0.82)
    for x, y, z, sx, sy, sz in ((-3.4, 1.6, 1.0, 4.6, 6.0, 5.4), (3.4, 1.8, 0.9, 4.6, 6.4, 5.0), (0, 2.6, 4.2, 7.0, 6.0, 3.6), (0, 5.0, 1.2, 7.0, 5.0, 6.0), (-5.0, -0.4, 0.3, 2.4, 2.2, 2.0), (5.2, 0.0, 0.2, 2.2, 2.0, 1.6)):
        k.lump("rock", (x, y, z), (sx, sy, sz), k.tone(1.0) * np.array(grey), 0.13)
    k.solid((-3.0, 2.2, 1.6), (3.3, 5.0, 4.4))
    k.solid((3.0, 2.2, 1.6), (3.3, 5.0, 4.4))
    k.solid((0, 3.2, 3.9), (6.4, 5.0, 2.4))
    k.solid((0, 4.2, 1.6), (5.0, 2.4, 4.0))
    # It is dark in there.
    k.block("oak", (0, 2.6, 1.3), (2.8, 0.1, 2.8), 0, (0.015, 0.014, 0.013))
    for i, y in enumerate((-1.1, 0.4, 1.9)):
        dark = 1.0 - 0.35 * i
        for x in (-1.22, 1.22):
            k.beam([(x * 1.06, y, -0.3), (x, y, 2.35)], 0.27, tint=k.tone(0.8 * dark), rough=0.02, bevel=0.2, solid=True)
        k.beam([(-1.65, y, 2.45), (1.65, y, 2.45)], 0.30, tint=k.tone(0.85 * dark), rough=0.02, bevel=0.2)
    for i in range(8):
        k.beam([(-1.3 + i * 0.37, -1.2, 2.66), (-1.3 + i * 0.37, 2.2, 2.66)], 0.33, 0.07, tint=k.tone(0.6), rough=0.02)
    for x in (-0.42, 0.42):
        k.beam([(x, -5.0, 0.07), (x, 2.4, 0.07)], 0.09, 0.09, tint=k.tone(0.55), rough=0.01)
    for i in range(10):
        k.block("oak", (0, -4.8 + i * 0.75, 0.03), (1.3, 0.2, 0.06), k.rng.normal() * 0.05, k.tone(0.8), rough=0.02)
    for i in range(16):
        s = k.rng.uniform(0.2, 0.55)
        side = 1 if i % 2 else -1
        k.lump("rock", (side * k.rng.uniform(1.7, 4.6), k.rng.uniform(-3.4, -1.2), 0.05), (s, s * 0.9, s * 0.7), k.tone(0.9) * np.array(grey), 0.12)
    k.spot("inside", (0, 0.2, 0))


def barrow(k):
    """A burial mound with a stone doorway in front."""
    k.lump("rock", (0, 1.0, -0.4), (10.5, 9.0, 6.4), (0.30, 0.31, 0.13), 0.06)
    k.solid((0, 1.2, 0.6), (6.6, 5.6, 3.6))
    k.solid((0, 1.2, 0.2), (8.8, 4.2, 2.2))
    k.solid((0, 1.4, 0.2), (4.6, 7.4, 2.2))
    for x in (-1.0, 1.0):
        k.block("rock", (x, -3.25, 0.75), (0.55, 0.8, 2.0), k.rng.normal() * 0.08, k.tone(0.85), rough=0.05, bevel=0.08, solid=True)
    k.block("rock", (0, -3.25, 1.95), (3.0, 0.95, 0.5), 0.03, k.tone(0.85), rough=0.06, bevel=0.1, solid=True)
    k.block("rock", (0, -2.85, 0.75), (1.5, 0.3, 1.9), 0, (0.16, 0.15, 0.14), rough=0.04, solid=True)
    for i in range(18):
        a = math.tau * i / 18
        if abs(a - 1.5 * math.pi) < 0.35:
            continue
        s = k.rng.uniform(0.4, 0.8)
        k.lump("rock", (math.cos(a) * 5.0, 1.0 + math.sin(a) * 4.3, 0.05), (s, s, s * 0.9), k.tone(0.75), 0.12)


def waterwheel(k):
    """Turned by the river, about an axle that runs towards -Y, into the mill."""
    k.beam([(0, 0.7, 0), (0, -5.6, 0)], 0.24, bevel=0.25, tint=k.tone(0.8))
    for y in (-0.42, 0.42):
        for i in range(16):
            a, b = math.tau * i / 16, math.tau * (i + 1) / 16
            for r in (1.95, 1.45):
                k.beam([(math.cos(a) * r, y, math.sin(a) * r), (math.cos(b) * r, y, math.sin(b) * r)], 0.10, 0.12, up=(0, 1, 0), tint=k.tone(0.8), rough=0.01)
        for i in range(4):
            a = math.pi * i / 4
            k.beam([(math.cos(a) * 1.9, y, math.sin(a) * 1.9), (-math.cos(a) * 1.9, y, -math.sin(a) * 1.9)], 0.11, up=(0, 1, 0), tint=k.tone(0.85))
    for i in range(16):
        a = math.tau * (i + 0.5) / 16
        k.block("oak", (math.cos(a) * 1.78, 0, math.sin(a) * 1.78), (0.68, 0.92, 0.05), 0, k.tone(0.7), tilt=(0, -a), rough=0.01)


ALL = {
    "cottage1": lambda n, p: cottage(n, 1, 5.4, 5.0, preview=p),
    "cottage2": lambda n, p: cottage(n, 2, 6.0, 5.6, 2.45, 0.86, LIME * (0.98, 0.90, 0.74), p),
    "cottage3": lambda n, p: cottage(n, 3, 5.0, 4.8, 2.3, 0.96, LIME * (0.86, 0.84, 0.80), p),
    "inn": inn,
    "smithy": smithy,
    "church": church,
    "mill": mill,
    "sails": sails,
    "abandoned": abandoned,
    "ruin": ruin,
    "town1": lambda n, p: townhouse(n, 81, 5.2, 7.0, 1, 1, "tiles", p),
    "town2": lambda n, p: townhouse(n, 82, 4.8, 6.6, 2, 2, "tiles", p, LIME * (1.0, 0.86, 0.62)),
    "town3": lambda n, p: townhouse(n, 83, 5.6, 7.2, 1, 0, "thatch", p, LIME * (0.92, 0.80, 0.70)),
    "city_wall": city_wall,
    "tower": tower,
    "gatehouse": gatehouse,
    "keep": keep,
    "well": simple(90, well),
    "cart": simple(91, cart),
    "hurdle": simple(92, hurdle),
    "stakes": simple(93, stakes),
    "tent": simple(94, tent),
    "crate": simple(95, crate),
    "chest": simple(96, chest),
    "hay": simple(97, hay),
    "fire_pit": simple(98, fire_pit),
    "log_seat": simple(99, log_seat),
    "stall": simple(100, stall),
    "grave": simple(106, grave),
    "menhir": simple(107, menhir),
    "boat": simple(101, boat),
    "sailboat": simple(108, sailboat, False),
    "wreck": simple(109, wreck),
    "jetty": simple(102, jetty, False),
    "signpost": simple(103, signpost),
    "shrine": simple(104, shrine),
    "bridge": simple(110, bridge, False),
    "mine": simple(111, mine),
    "barrow": simple(112, barrow),
    "waterwheel": simple(113, waterwheel, False),
    "barrel": simple(105, lambda k: barrel_at(k, 0, 0, 0)),
}

if __name__ == "__main__":
    os.makedirs(MODELS, exist_ok=True)
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    folder = None
    if "--preview" in args:
        i = args.index("--preview")
        folder = args[i + 1]
        del args[i : i + 2]
        os.makedirs(folder, exist_ok=True)
    for name, make in ALL.items():
        if not args or name in args:
            make(name, folder)
