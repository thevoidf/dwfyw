"""Shapes the land and writes assets/land.bin.

    blender -b --factory-startup -P art/land.py -- [--preview FILE]

In the middle, from west to east: an island, the sea, the village, a forest, a
meadow, more forest, and the city on its hill. Around that lie four lands where
it is always the same season: spring in the north-west, winter in the
north-east, summer in the south-west and fall in the south-east. The places here
must match those in src/terrain.rs, which a test there checks.

The file holds, in little endian: columns and rows (u32 each), then that many
heights (f32, one per metre), then for every half metre eight bytes: fallen
leaves, road, rock, sand, autumn, withered, forest, lushness. Last, for every
four metres, four bytes: how much it is spring, summer, fall and winter.
"""

import os
import sys

import bpy
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from surfaces import smoothstep  # noqa: E402

WIDE, TALL = 512, 256  # metres of the middle of the mainland, around the origin
SEA = 256  # metres more to the west, with the island in them
ISLE = (-400, 0, 62)  # x, z, radius
OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets/land.bin")

# x, z, radius, height above the sea.
SITES = {
    "village": (-165, 8, 30, 3.4),
    "city": (192, 0, 50, 15.0),
    "ruin": (-62, -70, 9, None),
    "camp": (-78, 72, 13, None),
    "inn": (-66, 15, 9, None),
    "inn2": (62, -15, 9, None),
    "mill": (-2, -24, 6, None),
    "mill2": (32, 26, 6, None),
    "abandoned": (-106, -18, 6, None),
    "abandoned2": (104, 21, 6, None),
}
ROAD = [(-192, 10), (-165, 8), (-138, 4), (-116, -3), (-92, 3), (-66, 2), (-40, -8), (-14, -6), (16, 6), (44, 4), (66, -2),
        (92, 8), (114, 4), (130, -2), (146, 0), (192, 0), (214, 0)]
TRACKS = [
    [(-92, 3), (-82, -26), (-62, -70)],
    [(-66, 2), (-84, 34), (-78, 72)],
    [(-66, 2), (-66, 10)],
    [(66, -2), (62, -9)],
    [(-14, -6), (-2, -20)],
    [(32, 5), (32, 21)],
    [(-116, -3), (-106, -13)],
    [(104, 7), (104, 16)],
    [(-165, 8), (-168, 34)],
]

# The whole map, with the seasons: west, north, width, height.
WEST, NORTH, ALL_WIDE, ALL_TALL = -512, -384, 896, 768
# Like SITES.
FAR_SITES = {
    # Spring
    "orchard": (-118, -222, 26, None),
    "abbey": (-28, -192, 15, None),
    "watermill": (-124, -262, 4, 1.9),
    "stones": (-150, -332, 9, None),
    # Summer
    "market": (-110, 232, 30, None),
    "harbour": (-204, 280, 16, 2.4),
    "manor": (-18, 290, 14, None),
    "cove": (-86, 308, 9, 2.2),
    # Fall
    "hunters": (150, 226, 24, None),
    "barrows": (252, 290, 14, None),
    "sunken": (112, 306, 9, 1.7),
    "ring": (318, 206, 9, None),
    # Winter
    "miners": (216, -206, 26, None),
    "mine": (146, -298, 10, None),
    "hospice": (324, -66, 10, None),
    "keep": (304, -328, 16, None),
}
FAR_ROADS = [
    # From the middle to each season.
    [(-62, -70), (-76, -80), (-84, -104), (-76, -138), (-92, -176), (-118, -218)],
    [(-168, 34), (-172, 70), (-160, 104), (-150, 140), (-130, 180), (-110, 226)],
    [(104, 16), (112, 56), (106, 96), (118, 134), (140, 176), (150, 220)],
    [(66, -2), (82, -24), (84, -60), (76, -100), (92, -138), (130, -172), (180, -190), (212, -202)],
    # And from one season to the next.
    [(-118, -218), (-50, -232), (10, -246), (72, -222), (130, -172)],
    [(-110, 226), (-40, 240), (40, 228), (100, 236), (150, 220)],
    [(150, 220), (214, 212), (262, 166), (304, 90), (318, 10), (306, -80), (272, -150), (212, -202)],
]
FAR_TRACKS = [
    [(-118, -218), (-160, -214), (-206, -212)],
    [(-140, -217), (-147, -250), (-150, -272), (-153, -300), (-150, -326)],
    [(-118, -218), (-122, -236), (-124, -252)],
    [(-50, -232), (-28, -200)],
    [(-110, 226), (-170, 254), (-204, 278)],
    [(-40, 240), (-18, 282)],
    [(-18, 284), (-50, 300), (-86, 306)],
    [(214, 212), (240, 262), (250, 282)],
    [(100, 236), (112, 270), (112, 300)],
    [(262, 166), (292, 190), (312, 204)],
    [(212, -202), (238, -262), (270, -300), (300, -320)],
    [(212, -202), (168, -250), (147, -290)],
    [(309, -66), (318, -66)],
]
RIVER = [(104, -372), (80, -340), (30, -300), (-30, -280), (-80, -274), (-130, -278), (-170, -266), (-200, -244), (-300, -226)]
LAKE = (286, -250, 40, 25, 13.0)  # x, z, half as wide and long, level of the ice
BOG = (112, 306, 38, 21, 1.35)
# Fields lie in a grid that is turned a little: columns and rows in it.
FIELD, FIELD_TURN = (26, 17), 0.35
# Column, row, and what grows there: 0 is wheat, 1 lavender, 2 vines.
FIELDS = [
    (0, 10, 0), (-2, 11, 0), (-1, 11, 0), (-4, 12, 0), (-1, 12, 0), (3, 11, 0), (-4, 16, 0),
    (0, 11, 1), (0, 12, 1), (-4, 14, 1),
    (3, 14, 2), (4, 14, 2), (4, 15, 2), (4, 16, 2), (1, 15, 2), (1, 16, 2),
]


def value_noise(x, z, seed):
    """Smooth noise in 0..1 at any point."""
    table = np.random.default_rng(seed).random((256, 256))
    xi, zi = np.floor(x).astype(int), np.floor(z).astype(int)
    fade = lambda t: t * t * t * (t * (t * 6 - 15) + 10)
    fx, fz = fade(x - xi), fade(z - zi)
    at = lambda i, j: table[(zi + j) % 256, (xi + i) % 256]
    return (at(0, 0) * (1 - fx) + at(1, 0) * fx) * (1 - fz) + (at(0, 1) * (1 - fx) + at(1, 1) * fx) * fz


def fbm(x, z, size, octaves, seed, gain=0.5):
    total = weight = 0.0
    for i in range(octaves):
        k = 2.03**i / size
        total = total + gain**i * value_noise(x * k + i * 17.3, z * k + i * 9.1, seed + i)
        weight += gain**i
    return total / weight


def ridged(x, z, size, octaves, seed):
    total = weight = 0.0
    for i in range(octaves):
        k = 2.03**i / size
        total = total + 0.5**i * (1 - np.abs(2 * value_noise(x * k + i * 7, z * k, seed + i) - 1)) ** 2
        weight += 0.5**i
    return total / weight


def distance(x, z, line):
    """How far points are from a line, and how far along it the nearest spot is."""
    best, where = np.full(x.shape, 1e9), np.zeros(x.shape)
    gone = 0.0
    for (ax, az), (bx, bz) in zip(line, line[1:]):
        dx, dz = bx - ax, bz - az
        long = np.hypot(dx, dz)
        t = np.clip(((x - ax) * dx + (z - az) * dz) / long**2, 0, 1)
        d = np.hypot(x - ax - t * dx, z - az - t * dz)
        where = np.where(d < best, gone + t * long, where)
        best = np.minimum(best, d)
        gone += long
    return best, where


def smooth_line(line, rounds=3):
    """Rounds off the corners of a path."""
    p = np.array(line, float)
    for _ in range(rounds):
        q, r = p[:-1] * 0.75 + p[1:] * 0.25, p[:-1] * 0.25 + p[1:] * 0.75
        p = np.concatenate([p[:1], np.stack([q, r], 1).reshape(-1, 2), p[-1:]])
    return [tuple(v) for v in p]


def look(h, x, z):
    """Height between grid points, and the slope there."""
    rows, cols = h.shape
    x, z = np.clip(x, 0, cols - 1.001), np.clip(z, 0, rows - 1.001)
    i, j = x.astype(int), z.astype(int)
    fx, fz = x - i, z - j
    a, b, c, d = h[j, i], h[j, i + 1], h[j + 1, i], h[j + 1, i + 1]
    top, low = a + (b - a) * fx, c + (d - c) * fx
    return top + (low - top) * fz, (b - a) * (1 - fz) + (d - c) * fz, low - top


def erode(h, drops, seed, n=6000):
    """Rain: `n` drops at once, each carrying soil downhill and letting it go. Too
    many for the size of the land dig all at once and tear it apart."""
    rng = np.random.default_rng(seed)
    rows, cols = h.shape
    for _ in range(drops // n):
        x, z = rng.random(n) * (cols - 2), rng.random(n) * (rows - 2)
        vx, vz, speed, water, soil = np.zeros(n), np.zeros(n), np.ones(n), np.ones(n), np.zeros(n)
        for _ in range(42):
            now, gx, gz = look(h, x, z)
            vx, vz = vx * 0.12 - gx * 0.88, vz * 0.12 - gz * 0.88
            long = np.hypot(vx, vz) + 1e-9
            nx, nz = x + vx / long, z + vz / long
            inside = (nx > 1) & (nx < cols - 2) & (nz > 1) & (nz < rows - 2)
            after, _, _ = look(h, nx, nz)
            fall = after - now
            hold = np.maximum(-fall, 0.01) * speed * water * 5.0
            drop = np.where(fall > 0, np.minimum(fall, soil), np.maximum((soil - hold) * 0.2, 0))
            take = np.where((fall <= 0) & (soil < hold), np.minimum((hold - soil) * 0.24, -fall), 0)
            change = (drop - take) * inside
            i, j = x.astype(int), z.astype(int)
            fx, fz = x - i, z - j
            for di, dj, w in ((0, 0, (1 - fx) * (1 - fz)), (1, 0, fx * (1 - fz)), (0, 1, (1 - fx) * fz), (1, 1, fx * fz)):
                np.add.at(h, (j + dj, i + di), change * w * 0.6)
            soil = soil - change
            speed = np.sqrt(np.maximum(speed**2 - fall * 3, 0.01))
            water *= 0.975
            x, z = np.where(inside, nx, x), np.where(inside, nz, z)
    return h


def blur(h, times):
    for _ in range(times):
        p = np.pad(h, 1, mode="edge")
        h = (p[:-2, 1:-1] + p[2:, 1:-1] + p[1:-1, :-2] + p[1:-1, 2:] + 4 * h) / 8
    return h


def bigger(h):
    """From one value per metre to one per half metre."""
    z, x = np.mgrid[0 : TALL * 2 + 1, 0 : WIDE * 2 + 1] / 2
    return look(h, x, z)[0]


def shape():
    z, x = np.mgrid[0 : TALL + 1, 0 : WIDE + 1].astype(float)
    x, z = x - WIDE / 2, z - TALL / 2
    h = 5.5 + (fbm(x, z, 58, 5, 1) - 0.5) * 15 + smoothstep(60, 170, x) * 6
    # The meadow lies open and gently rolling.
    meadow = smoothstep(-44, -18, x) * smoothstep(76, 48, x)
    h = h * (1 - meadow * 0.6) + (6.5 + (fbm(x, z, 80, 2, 5) - 0.5) * 7) * meadow * 0.6
    # Rocky hills shut it in to the north, south and east.
    away = np.maximum(np.abs(z) - 84 + 14 * (fbm(x, z, 46, 3, 11) - 0.5), (x - 232) * 1.3)
    hills = smoothstep(0, 44, away)
    inland = smoothstep(-226, -170, x)
    h += hills * (12 + 34 * ridged(x, z, 62, 5, 15)) * (0.25 + 0.75 * inland)
    h = erode(h, 150_000, 3)
    # The coast wanders. Beyond it the bottom falls away.
    shore = -206 + 18 * (fbm(z * 0, z, 44, 3, 21) - 0.5) + 16 * smoothstep(60, 120, np.abs(z))
    beach = x - shore
    sea = -0.9 + beach * 0.10
    low = np.where(beach < 0, np.maximum(beach * 0.16 - 0.0, -7.0), beach * 0.085)
    h = h * smoothstep(4, 40, beach) + low * (1 - smoothstep(4, 40, beach))
    # Headlands of rock at both ends of the bay.
    head = smoothstep(62, 92, np.abs(z)) * smoothstep(-6, 5, beach) * smoothstep(70, 30, beach)
    h += head * (4 + 9 * ridged(x, z, 26, 4, 33))
    for sx, sz, r, level in SITES.values():
        d = np.hypot(x - sx, z - sz)
        if level is None:
            level = h[(d < r)].mean()
        h += (level - h) * (1 - smoothstep(r + 1, r * 1.35 + 8, d))
    # Roads follow the land, but keep level from side to side.
    worn = np.zeros(h.shape)
    for line, wide in [(smooth_line(ROAD), 2.1), *[(smooth_line(t), 1.0) for t in TRACKS]]:
        d, along = distance(x, z, line)
        length = int(along.max()) + 2
        p = np.array(line)
        run = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]
        s = np.arange(length)
        level = look(h, np.interp(s, run, p[:, 0]) + WIDE / 2, np.interp(s, run, p[:, 1]) + TALL / 2)[0]
        pad = 14
        level = np.convolve(np.pad(level, pad, mode="edge"), np.hanning(2 * pad + 1) / pad, "valid")
        target = np.interp(along, s, level) - 0.10
        h += (target - h) * (1 - smoothstep(wide * 0.8, wide + 5.0, d))
        worn = np.maximum(worn, 1 - smoothstep(wide * 0.55, wide * 1.25, d))
    built = {}
    for name, (sx, sz, r, _) in SITES.items():
        built[name] = 1 - smoothstep(r, r * 1.35 + 8, np.hypot(x - sx, z - sz))
    return x, z, h, beach, built


def paint(h, beach, built):
    """What covers the ground, twice as finely as the heights."""
    z, x = np.mgrid[0 : TALL * 2 + 1, 0 : WIDE * 2 + 1] / 2
    x, z = x - WIDE / 2, z - TALL / 2
    fine, beach = bigger(h), bigger(beach)
    built = {k: bigger(v) for k, v in built.items()}
    gz, gx = np.gradient(fine, 0.5)
    flat = 1 / np.sqrt(1 + gx**2 + gz**2)
    n = lambda size, seed, octaves=4: fbm(x, z, size, octaves, seed)
    # Paths wander a little and have ragged edges.
    wx, wz = x + (n(9, 50) - 0.5) * 3, z + (n(9, 55) - 0.5) * 3
    road = np.zeros(x.shape)
    for line, wide in [(smooth_line(ROAD), 1.9), *[(smooth_line(t), 0.85) for t in TRACKS]]:
        d, _ = distance(wx, wz, line)
        road = np.maximum(road, 1 - smoothstep(wide * 0.7, wide * 1.5, d + (n(2.2, 60) - 0.5) * 1.8))
    yard = np.maximum.reduce([built["village"], built["camp"], built["inn"], built["inn2"]])
    ragged = smoothstep(0.42, 0.60, n(5.5, 64))
    road = np.maximum(road, smoothstep(0.6, 1.0, yard) * ragged * 0.9)
    road = np.maximum(road, smoothstep(0.85, 1.0, built["city"]) * (0.55 + 0.45 * ragged))
    for name in ("mill", "mill2", "ruin", "abandoned", "abandoned2"):
        road = np.maximum(road, smoothstep(0.7, 1.0, built[name]) * ragged * 0.6)
    rock = smoothstep(0.86, 0.74, flat + (n(6, 70) - 0.5) * 0.16)
    sand = smoothstep(11, 5, beach + (n(8, 75) - 0.5) * 7) * (1 - rock)
    any_site = np.maximum.reduce(list(built.values()))
    # Two woods with a meadow between them, thinning out towards the shore.
    woods = smoothstep(-150, -124, x) * smoothstep(-22, -46, x) + smoothstep(68, 84, x) * smoothstep(150, 126, x)
    woods = np.maximum(woods, smoothstep(58, 80, np.abs(z)) * smoothstep(-190, -165, x) * 0.8)
    clearing = np.hypot(x + 128, z + 1)
    lane, _ = distance(x, z, smooth_line(ROAD))
    forest = woods * (0.45 + 0.8 * n(18, 80)) * (1 - smoothstep(0.02, 0.45, any_site)) * smoothstep(3.2, 6.0, lane)
    forest = forest * smoothstep(4, 10, clearing) * smoothstep(0.66, 0.80, flat) * (1 - np.minimum(road * 1.5, 1)) * (1 - sand)
    lone = 0.045 * (1 - woods) * (1 - smoothstep(0.02, 0.4, any_site)) * smoothstep(5, 8, lane) * smoothstep(16, 40, beach)
    forest = np.maximum(forest, lone * (1 - np.minimum(road * 1.5, 1)))
    autumn = smoothstep(0.43, 0.58, n(36, 90))
    withered = smoothstep(0.585, 0.67, n(32, 95)) * smoothstep(16, 40, clearing) * (1 - built["village"])
    litter = np.clip(woods, 0, 1) * smoothstep(0.30, 0.62, n(10, 100) * 0.55 + autumn * 0.38 + 0.10)
    litter = litter * (1 - road) * (1 - sand) * (1 - smoothstep(0.2, 0.8, any_site)) * (1 - withered * 0.5)
    lush = n(7, 105)
    layers = np.stack([litter, road * (1 - sand * 0.7), rock, sand, autumn, withered, np.clip(forest, 0, 1), lush], -1)
    return (np.clip(layers, 0, 1) * 255 + 0.5).astype(np.uint8)


def island():
    """The land west of the mainland: an island with one rocky hill. It is made
    on its own, so that changing it leaves the mainland as it is."""
    z, x = np.mgrid[0 : TALL + 1, 0:SEA].astype(float)
    x, z = x - WIDE / 2 - SEA, z - TALL / 2
    cx, cz, r = ISLE
    around = np.hypot((x - cx) / 1.12, (z - cz) / 0.92)
    # Bays and headlands.
    beach = r - around + (fbm(x, z, 40, 4, 201) - 0.5) * 34
    h = 2.2 + (fbm(x, z, 34, 4, 205) - 0.42) * 9
    hill = np.exp(-(((x - cx + 26) / 27) ** 2 + ((z - cz + 16) / 22) ** 2))
    h = h + hill * (7 + 17 * ridged(x, z, 34, 5, 211))
    h = erode(h, 40_000, 7, 1500)
    assert np.abs(h).max() < 60, "the rain has torn the island apart"
    low = np.where(beach < 0, np.maximum(beach * 0.16, -7.0), beach * 0.085)
    h = h * smoothstep(4, 26, beach) + low * (1 - smoothstep(4, 26, beach))
    # Cliffs in the west, where the weather comes from.
    cliff = smoothstep(-20, -44, x - cx) * smoothstep(-3, 5, beach) * smoothstep(34, 14, beach)
    h += cliff * (3 + 7 * ridged(x, z, 20, 4, 221))
    # What covers it, twice as finely.
    pad = lambda a: np.pad(a, ((0, 0), (0, 1)), mode="edge")
    z, x = np.mgrid[0 : TALL * 2 + 1, 0 : SEA * 2] / 2
    fine, beach = look(pad(h), x, z)[0], look(pad(beach), x, z)[0]
    x, z = x - WIDE / 2 - SEA, z - TALL / 2
    gz, gx = np.gradient(fine, 0.5)
    flat = 1 / np.sqrt(1 + gx**2 + gz**2)
    n = lambda size, seed, octaves=4: fbm(x, z, size, octaves, seed)
    rock = smoothstep(0.86, 0.74, flat + (n(6, 230) - 0.5) * 0.16)
    sand = smoothstep(13, 7, beach + (n(8, 231) - 0.5) * 7) * (1 - rock)
    woods = smoothstep(14, 26, beach) * smoothstep(0.44, 0.56, n(26, 232, 3))
    forest = woods * (0.40 + 0.6 * n(14, 233)) * smoothstep(0.66, 0.80, flat) * (1 - sand)
    forest = np.maximum(forest, 0.03 * smoothstep(12, 20, beach) * (1 - rock))
    # A place for the dead.
    withered = smoothstep(0.50, 0.60, n(30, 234)) * smoothstep(8, 20, beach)
    autumn = smoothstep(0.50, 0.66, n(30, 235))
    litter = woods * smoothstep(0.35, 0.65, n(10, 236)) * (1 - sand) * 0.8
    layers = np.stack([litter, 0 * x, rock, sand, autumn, withered, forest, n(7, 237)], -1)
    return h, (np.clip(layers, 0, 1) * 255 + 0.5).astype(np.uint8)


def in_field(x, z, margin, only=None):
    """1 in the fields, or those of one crop, and 0 outside."""
    c, s = np.cos(FIELD_TURN), np.sin(FIELD_TURN)
    p, q = (x * c + z * s) / FIELD[0], (-x * s + z * c) / FIELD[1]
    yes = np.zeros(x.shape)
    for i, j, crop in FIELDS:
        if only not in (None, crop):
            continue
        edge = np.minimum(np.minimum(p - i, i + 1 - p) * FIELD[0], np.minimum(q - j, j + 1 - q) * FIELD[1])
        yes = np.maximum(yes, smoothstep(margin - 0.4, margin + 0.4, edge))
    return yes


def seasons(old, old_layers):
    """The whole map: the middle as it is, and the four seasons around it."""
    f = lambda size, octaves, seed: fbm(x, z, size, octaves, seed)
    z, x = np.mgrid[0 : ALL_TALL + 1, 0 : ALL_WIDE + 1].astype(float)
    x, z = x + WEST, z + NORTH
    # The middle, and how much of it there is anywhere. It is worn away only at
    # its very edges.
    side = -NORTH - TALL // 2
    middle = np.pad(old, ((side, side), (0, ALL_WIDE - SEA - WIDE)), mode="edge")
    edge = np.where(x < -WIDE / 2, TALL / 2 - np.abs(z), np.minimum(WIDE / 2 - x, TALL / 2 - np.abs(z)))
    keep = smoothstep(0, 13, edge + (f(18, 2, 305) - 0.5) * 6 * (x > -WIDE / 2)) * (edge > 0)
    # Which season it is where.
    warp = lambda seed: (f(38, 4, seed) - 0.5) * 60
    wob = (f(70, 4, 331) - 0.5) * 120
    east, south = smoothstep(-8, 40, x - 14 + wob), smoothstep(-26, 26, z + wob * 0.6)
    away = 1 - smoothstep(150, 102, np.maximum(np.abs(z), x - 128) + (f(26, 3, 332) - 0.5) * 24)
    share = np.stack([(1 - east) * (1 - south), (1 - east) * south, east * south, east * (1 - south)])
    sp, su, au, wi = share
    # Where the sea begins, in the west and in the south.
    coast = x + 222 + (f(60, 4, 341) - 0.5) * 64 + 14 * np.exp(-(((z + 320) / 50) ** 2))
    # It joins that of the middle.
    for row in (0, TALL):
        ends = x[0, SEA + np.argmax(old[row, SEA:] > 0)]
        k = np.exp(-(((z - row + TALL / 2) / 30) ** 2))
        coast = coast * (1 - k) + (x - ends) * k
    southern = 352 - z + (f(54, 4, 343) - 0.5) * 60 - 22 * smoothstep(40, -120, x) + 90 * smoothstep(110, 220, x)
    beach = np.minimum(coast, southern)

    wx, wz = x + warp(391), z + warp(395)
    peaks = ridged(wx * 0.86 + wz * 0.5, wz * 0.86 - wx * 0.5, 105, 5, 354)
    h = sp * (5 + f(50, 4, 351) * 10) + su * (4 + f(62, 4, 352) * 13) + au * (6 + f(44, 5, 353) * 24)
    h += wi * (13 + 44 * peaks * smoothstep(-120, -300, z - (x - 260) * 0.35) + f(40, 5, 355) * 18)
    # Hills around the middle, and others along the edge of the map.
    rim = np.exp(-(((np.abs(z) - 134) / 15) ** 2)) * (x < 262) * smoothstep(-205, -150, x) + np.exp(-(((x - 264) / 13) ** 2)) * (np.abs(z) < 128)
    h += rim * (5 + 11 * ridged(wx * 0.8 + wz * 0.6, wz * 0.8 - wx * 0.6, 40, 3, 357))
    outer = smoothstep(340, 380, np.maximum(np.maximum(x, -z), np.where(x > 150, z, 0)) + (f(30, 3, 358) - 0.5) * 16)
    h += outer * (9 + 26 * ridged(x, z, 48, 4, 359))
    h = erode(h, 420_000, 11)
    river, _ = distance(x, z, smooth_line(RIVER))
    river += (f(14, 2, 308) - 0.5) * 1.6
    # The valley of the river, wider the lower it gets.
    inland = np.maximum(h - 1.6, 0)
    h = h - inland * (1 - smoothstep(6, 70, river) ** 0.8) * (1 - 0.25 * smoothstep(10, 90, x))
    h = np.maximum(h, 1.3)
    low = np.where(beach < 0, np.maximum(beach * 0.16, -7.0), beach * 0.085)
    h = h * smoothstep(4, 34, beach) + low * (1 - smoothstep(4, 34, beach))
    # Rocky headlands here and there.
    head = smoothstep(0.55, 0.70, f(46, 3, 361)) * smoothstep(-5, 5, beach) * smoothstep(50, 24, beach) * smoothstep(20, 50, river)
    h += head * (3 + 8 * ridged(x, z, 26, 4, 362))
    level = lambda k, to: h + (to - h) * k
    for lx, lz, a, b, to in (LAKE, BOG):
        d = np.hypot((x - lx) / a, (z - lz) / b) + (f(18, 3, 363) - 0.5) * 0.45
        h = level(1 - smoothstep(1.05, 2.4, d), to + 0.55)
        if to == LAKE[4]:
            lake = d
        else:
            bog = d
    h = middle * keep + h * (1 - keep)
    levels = {}
    for name, (sx, sz, r, to) in FAR_SITES.items():
        d = np.hypot(x - sx, z - sz)
        if to is None:
            to = max(h[d < r].mean(), 2.6)
        levels[name] = to
        h = level(1 - smoothstep(r + 1, r * 1.35 + 8, d), to)
    worn, road = np.zeros(h.shape), np.full(h.shape, 1e9)
    lines = [(smooth_line(line), 2.0) for line in FAR_ROADS] + [(smooth_line(line), 1.0) for line in FAR_TRACKS]
    for line, wide in lines:
        d, along = distance(x, z, line)
        p = np.array(line)
        run = np.r_[0, np.cumsum(np.hypot(*np.diff(p, axis=0).T))]
        s = np.arange(int(along.max()) + 2)
        way = look(h, np.interp(s, run, p[:, 0]) - WEST, np.interp(s, run, p[:, 1]) - NORTH)[0]
        pad = 44 if wide > 1.5 else 20  # carts have to get up there
        way = np.convolve(np.pad(way, pad, mode="edge"), np.hanning(2 * pad + 1) / pad, "valid")
        target = np.maximum(np.interp(along, s, way) - 0.08, 0.7)
        # Cut into the hills with gentle banks. What the middle has keeps its shape.
        bank = 5.0 + 9.0 * (1 - keep)
        h = level(1 - smoothstep(wide * 1.5, wide * 1.5 + bank, d), target)
        road = np.minimum(road, d - wide)
    # Roads must not cut into the places they lead to.
    for name, (sx, sz, r, _) in FAR_SITES.items():
        h = level(0.7 * (1 - smoothstep(r - 1, r + 4, np.hypot(x - sx, z - sz))), levels[name])
    # The banks at both ends of the bridge, and the mill's.
    for px, pz, r, to in ((-150, -284.5, 1.5, 1.1), (-150, -259.5, 1.5, 1.1), (-124, -262, 6, 1.9)):
        h = level(1 - smoothstep(r, r + 9, np.hypot(x - px, z - pz)), to)
    # The river runs in its bed, and so does what lies under the ice.
    h = np.where(river < 9.5, np.minimum(h, -1.5 + 2.7 * smoothstep(3.0, 9.5, river)), h)
    h = level(1 - smoothstep(0.96, 1.05, lake), LAKE[4])
    pools = (1 - smoothstep(0.80, 1.0, bog)) * smoothstep(0.42, 0.56, f(9, 3, 364)) * smoothstep(9, 13, np.hypot(x - 112, z - 306)) * smoothstep(1.5, 3, road)
    h = level(pools, BOG[4] - 0.75)
    print(f"  Seasons from {h.min():.1f} to {h.max():.1f} m")

    # What covers it, twice as finely.
    coarse_x, coarse_z = x, z
    z, x = np.mgrid[0 : ALL_TALL * 2 + 1, 0 : ALL_WIDE * 2 + 1] / 2
    fine = lambda a: look(a, x, z)[0]
    all_h, beach, river, road, keep2, lake, bog = map(fine, (h, beach, river, road, keep, lake, bog))
    sp, su, au, wi = map(fine, share)
    x, z = x + WEST, z + NORTH
    gz, gx = np.gradient(all_h, 0.5)
    flat = 1 / np.sqrt(1 + gx**2 + gz**2)
    path = 1 - smoothstep(-0.7, 0.9, road + (f(2.2, 4, 360) - 0.5) * 1.8)
    path *= smoothstep(6.5, 8.5, river)
    ragged = smoothstep(0.42, 0.60, f(5.5, 4, 365))
    site = {k: 1 - smoothstep(r, r * 1.35 + 8, np.hypot(x - sx, z - sz)) for k, (sx, sz, r, _) in FAR_SITES.items()}
    any_site = np.maximum.reduce(list(site.values()))
    for name, much in dict(orchard=0.55, market=0.95, harbour=0.8, manor=0.6, hunters=0.8, miners=0.85, watermill=0.6, mine=0.95, hospice=0.7, keep=0.8, cove=0.3, abbey=0.4).items():
        path = np.maximum(path, smoothstep(0.75, 1.0, site[name]) * (0.3 + 0.7 * ragged) * much)
    rock = smoothstep(0.86, 0.74, flat + (f(6, 4, 370) - 0.5) * 0.16)
    sand = np.maximum(smoothstep(11, 5, beach + (f(8, 4, 375) - 0.5) * 7) * (1 - 0.6 * wi), smoothstep(8.5, 6.5, river))
    sand = sand * (1 - rock)
    fields = in_field(x, z, 0.8) * (1 - np.minimum(path * 1.5, 1))
    dense = f(34, 4, 381)
    woods = sp * smoothstep(0.50, 0.62, dense) * 0.85 + su * smoothstep(0.56, 0.68, dense) * 0.60
    woods += au * (0.25 + 0.75 * smoothstep(0.36, 0.52, dense)) + wi * smoothstep(0.46, 0.58, dense) * 0.85
    lone = sp * 0.07 + su * 0.045 + au * 0.12 + wi * 0.05
    forest = np.maximum(woods * (0.45 + 0.8 * f(18, 4, 380)), lone)
    # An orchard, in the village and next to it.
    trees = (np.hypot((x + 84) / 1.5, z + 206) < 25) & (np.hypot(x + 118, z + 222) > 27)
    forest = np.maximum(forest, trees * 0.8)
    clear = (1 - smoothstep(0.02, 0.45, any_site)) * smoothstep(1.2, 3.8, road) * smoothstep(10, 14, river) * smoothstep(1.05, 1.2, lake)
    clear = clear * smoothstep(14, 24, beach) * smoothstep(0.66, 0.80, flat) * (1 - sand) * (1 - in_field(x, z, -2.0))
    forest = forest * clear * smoothstep(58, 42, all_h)
    dead = smoothstep(0.02, 0.5, np.maximum.reduce([site["barrows"], site["sunken"], site["ring"]])) * 0.8
    dead = np.maximum(dead, (1 - smoothstep(1.0, 1.5, bog)) * 0.9)
    withered = np.clip(dead + au * smoothstep(0.60, 0.70, f(32, 4, 395)) * 0.7 + wi * 0.12, 0, 1)
    autumn = np.clip(au * (0.75 + 0.35 * f(20, 3, 390)) + su * 0.30 * smoothstep(0.4, 0.7, f(30, 3, 391)), 0, 1)
    litter = (au * smoothstep(0.30, 0.62, f(10, 4, 400) * 0.55 + 0.40) + sp * 0.0) * np.clip(woods * 1.2, 0, 1)
    litter = litter * (1 - path) * (1 - sand) * (1 - smoothstep(0.2, 0.8, any_site))
    # Wheat is golden even from far away, and grass grows between the vines.
    kind = [in_field(x, z, 0.8, crop) for crop in range(3)]
    path = np.maximum(path, fields * (0.30 * kind[0] + 0.80 * kind[1] + 0.45 * kind[2]))
    autumn = np.maximum(autumn, kind[0] * fields)
    lush = np.clip(f(7, 4, 405) + 0.10 * sp - 0.05 * su, 0, 1)
    new = np.clip(np.stack([litter, path * (1 - sand * 0.7), rock, sand, autumn, withered, forest, lush], -1), 0, 1) * 255
    was = np.pad(old_layers, ((side * 2, side * 2), (0, (ALL_WIDE - SEA - WIDE) * 2), (0, 0)), mode="edge").astype(float)
    was[..., 1] = np.where(road < 3.5, np.maximum(was[..., 1], path * 255), was[..., 1])
    was[..., 0] *= np.where(road < 3.5, 1 - path, 1)
    k = keep2[..., None]
    covers = (was * k + new * (1 - k) + 0.5).clip(0, 255).astype(np.uint8)

    # The woods in the middle stay, so that the game grows the same trees there.
    inner = (np.abs(z) <= TALL / 2) & (x <= WIDE / 2)
    covers[inner, 6] = was[inner, 6]

    k = np.where(coarse_x < -WIDE / 2 - 30, 1 - (np.abs(coarse_z) < 150), away)
    year = np.moveaxis(share * k, 0, -1)[::4, ::4]
    return h, covers, (year.clip(0, 1) * 255 + 0.5).astype(np.uint8)


def free_fields(h, covers):
    """Where there is room for a field."""
    c, s = np.cos(FIELD_TURN), np.sin(FIELD_TURN)
    towns = [FAR_SITES[k] for k in ("market", "manor", "harbour", "cove")]
    for j in range(8, 20):
        for i in range(-6, 8):
            p, q = np.meshgrid((i + np.linspace(0, 1, 9)) * FIELD[0], (j + np.linspace(0, 1, 7)) * FIELD[1])
            x, z = p * c - q * s, p * s + q * c
            a, b = ((x - WEST) * 2).astype(int), ((z - NORTH) * 2).astype(int)
            if a.min() < 0 or b.min() < 0 or b.max() >= covers.shape[0] or z.min() < 155 or x.max() > 60:
                continue
            what = covers[b, a]
            away = min(np.hypot(x - t[0], z - t[1]).min() - t[2] for t in towns)
            rough = h[b // 2, a // 2]
            if what[..., 1:4].max() < 90 and away > 1 and rough.min() > 1.5 and np.ptp(rough) < 5:
                print(f"  room for a field at {i, j}: {x.mean():.0f}, {z.mean():.0f}")


def preview(path, h, layers, year):
    c = layers[::2, ::2].astype(float) / 255
    color = np.array((0.16, 0.24, 0.07)) * (0.7 + 0.6 * c[..., 7:8])
    lay = lambda color, k, tint: color * (1 - k[..., None]) + np.array(tint) * k[..., None]
    color = lay(color, c[..., 4] * 0.45, (0.42, 0.30, 0.10))
    color = lay(color, c[..., 5] * 0.6, (0.32, 0.27, 0.20))
    color = lay(color, c[..., 0] * 0.8, (0.40, 0.18, 0.06))
    color = lay(color, c[..., 2], (0.42, 0.40, 0.36))
    color = lay(color, c[..., 1], (0.45, 0.35, 0.24))
    color = lay(color, c[..., 3], (0.72, 0.62, 0.42))
    much = np.repeat(np.repeat(year, 4, 0), 4, 1)[: h.shape[0], : h.shape[1]] / 255.0
    snow = np.pad(much[..., 3], ((0, h.shape[0] - much.shape[0]), (0, h.shape[1] - much.shape[1])), mode="edge")
    color = lay(color, snow * (1 - 0.6 * c[..., 1]) * (1 - 0.8 * c[..., 2]), (0.75, 0.80, 0.88))
    trees = np.random.default_rng(1).random(h.shape) < c[..., 6] * 0.25
    color[trees] *= 0.45
    color = np.where((h < 0)[..., None], np.array((0.10, 0.22, 0.28)) * np.exp(h * 0.15)[..., None], color)
    gz, gx = np.gradient(h)
    light = np.clip((0.75 * -gx + 0.55 * -gz + 0.46) / np.sqrt(1 + gx**2 + gz**2) / 1.0, 0, 1.4)
    rgb = np.clip(color * (0.35 + 1.4 * light[..., None]), 0, 1) ** (1 / 2.2)
    rgb = np.repeat(np.repeat(rgb[::-1], 2, 0), 2, 1)
    out = np.ones((*rgb.shape[:2], 4), np.float32)
    out[..., :3] = rgb
    image = bpy.data.images.new("map", rgb.shape[1], rgb.shape[0])
    image.pixels.foreach_set(out.ravel())
    image.file_format, image.filepath_raw = "PNG", path
    image.save()


if __name__ == "__main__":
    x, z, h, beach, built = shape()
    layers = paint(h, beach, built)
    west, cover = island()
    print(f"  The seam is {np.abs(west[:, -1] - h[:, 0]).max():.2f} m high")
    h, layers = np.concatenate([west, h], 1), np.concatenate([cover, layers], 1)
    h, layers, year = seasons(h, layers)
    with open(OUT, "wb") as file:
        np.array([ALL_WIDE + 1, ALL_TALL + 1], "<u4").tofile(file)
        h.astype("<f4").tofile(file)
        layers.tofile(file)
        year.tofile(file)
    print(f"MADE land: {h.min():.1f} to {h.max():.1f} m, {os.path.getsize(OUT) // 1024} KB")
    for name, (sx, sz, r, _) in {**SITES, **FAR_SITES}.items():
        print(f"  {name}: {h[sz - NORTH, sx - WEST]:.2f} m")
    if not FIELDS:
        free_fields(h, layers)
    if "--preview" in sys.argv:
        preview(sys.argv[sys.argv.index("--preview") + 1], h, layers, year)
