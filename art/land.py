"""Shapes the land and writes assets/land.bin.

    blender -b --factory-startup -P art/land.py -- [--preview FILE]

From west to east: an island, the sea, the village, a forest, a meadow, more
forest, and the city on its hill. The places here must match those in src/terrain.rs, which
a test there checks.

The file holds, in little endian: columns and rows (u32 each), then that many
heights (f32, one per metre), then for every half metre eight bytes: fallen
leaves, road, rock, sand, autumn, withered, forest, lushness.
"""

import os
import sys

import bpy
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from surfaces import smoothstep  # noqa: E402

WIDE, TALL = 512, 256  # metres of mainland, around the origin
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


def preview(path, h, layers):
    c = layers[::2, ::2].astype(float) / 255
    color = np.array((0.16, 0.24, 0.07)) * (0.7 + 0.6 * c[..., 7:8])
    lay = lambda color, k, tint: color * (1 - k[..., None]) + np.array(tint) * k[..., None]
    color = lay(color, c[..., 4] * 0.45, (0.42, 0.30, 0.10))
    color = lay(color, c[..., 5] * 0.6, (0.32, 0.27, 0.20))
    color = lay(color, c[..., 0] * 0.8, (0.40, 0.18, 0.06))
    color = lay(color, c[..., 2], (0.42, 0.40, 0.36))
    color = lay(color, c[..., 1], (0.45, 0.35, 0.24))
    color = lay(color, c[..., 3], (0.72, 0.62, 0.42))
    trees = np.random.default_rng(1).random(h.shape) < c[..., 6] * 0.25
    color[trees] *= 0.45
    color = np.where((h < 0)[..., None], np.array((0.10, 0.22, 0.28)) * np.exp(h * 0.15)[..., None], color)
    gz, gx = np.gradient(h)
    light = np.clip((0.75 * -gx + 0.55 * -gz + 0.46) / np.sqrt(1 + gx**2 + gz**2) / 1.0, 0, 1.4)
    rgb = np.clip(color * (0.35 + 1.4 * light[..., None]), 0, 1) ** (1 / 2.2)
    rgb = np.repeat(np.repeat(rgb[::-1], 3, 0), 3, 1)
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
    with open(OUT, "wb") as file:
        np.array([SEA + WIDE + 1, TALL + 1], "<u4").tofile(file)
        h.astype("<f4").tofile(file)
        layers.tofile(file)
    print(f"MADE land: {h.min():.1f} to {h.max():.1f} m, {os.path.getsize(OUT) // 1024} KB")
    for name, (sx, sz, r, _) in SITES.items():
        print(f"  {name}: {h[int(sz + TALL / 2), int(sx + WIDE / 2 + SEA)]:.2f} m")
    if "--preview" in sys.argv:
        preview(sys.argv[sys.argv.index("--preview") + 1], h, layers)
