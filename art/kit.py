"""Parts to put buildings together from: walls, beams, roofs, stones.

Blender's axes: Z is up, and the front of everything faces -Y (which becomes
+Z in the game). Sizes are in metres. Pieces are painted with a tint that the
game multiplies by a texture from surfaces.py, chosen by the material's name.
"""

import math
import os

import bmesh
import bpy
import numpy as np
from mathutils import noise as mnoise

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEXTURES = os.path.join(ROOT, "assets/textures")
MODELS = os.path.join(ROOT, "assets/models")

# How many metres wide each texture is.
TILE = {"rubble": 2.0, "ashlar": 3.0, "plaster": 2.0, "oak": 1.2, "thatch": 2.0, "tiles": 2.0,
        "rock": 3.0, "cloth": 1.0, "iron": 1.0, "straw": 1.0}
# Lifts the darker textures to how they look in daylight.
BRIGHT = {"oak": 1.1, "tiles": 1.25, "thatch": 1.2, "rubble": 1.15}
PLAIN = {"cloth": (0.6, 0.55, 0.45), "iron": (0.5, 0.5, 0.52), "straw": (0.8, 0.65, 0.4)}


def vec(*p):
    return np.array(p, float)


def unit(v):
    return v / np.linalg.norm(v)


def lumps(points, size, seed=0.0):
    """Smooth noise around zero for an array of points."""
    flat = points.reshape(-1, 3) / size + seed
    return np.array([mnoise.noise(p) for p in flat]).reshape(points.shape[:-1])


class Kit:
    def __init__(self, seed):
        self.rng = np.random.default_rng(seed)
        self.parts = {}
        self.solids = []
        self.spots = []

    def spot(self, name, at, turn=0.0):
        """A named place that the game looks up: where a fire burns, or a table top."""
        self.spots.append((name, tuple(at), turn))

    # ------------------------------------------------------------ basics

    def grid(self, mat, points, uv, tint=1.0, closed=False, flip=False):
        """A sheet of quads from points[row][column]."""
        rows, cols = points.shape[:2]
        verts, uvs, tints, faces = self.parts.setdefault(mat, ([], [], [], []))
        first = sum(len(v) for v in verts)
        verts.append(points.reshape(-1, 3))
        uvs.append(np.asarray(uv, float).reshape(-1, 2))
        tint = np.broadcast_to(np.asarray(tint, float), (3,)) if np.ndim(tint) < 2 else tint
        tints.append(np.broadcast_to(tint, (rows, cols, 3)).reshape(-1, 3))
        a = (np.arange(rows - 1)[:, None] * cols + np.arange(cols - 1)).ravel() + first
        quad = [a, a + 1, a + cols + 1, a + cols]
        faces.append(np.stack(quad[::-1] if flip else quad, -1))

    def solid(self, center, size, turn=0.0, tilt=(0.0, 0.0)):
        """Something to bump into: a box, turned about Z after tilting about X and Y."""
        self.solids.append((tuple(center), tuple(size), (tilt[0], tilt[1], turn)))

    def tone(self, base=1.0, spread=0.12):
        return base * self.rng.uniform(1 - spread, 1 + spread) * self.rng.uniform(0.96, 1.04, 3)

    def beam(self, path, wide, deep=None, up=(0, 0, 1), mat="oak", tint=None, rough=0.012, solid=False, bevel=0.14):
        """A timber along a line of points. `wide` is across, `deep` along `up`."""
        deep = deep or wide
        path = np.array(path, float)
        lengths = np.linalg.norm(np.diff(path, axis=0), axis=1)
        total = lengths.sum()
        steps = max(2, int(total / 0.35) + 1)
        at = np.interp(np.linspace(0, total, steps), np.r_[0, np.cumsum(lengths)], np.arange(len(path)))
        low = np.clip(at.astype(int), 0, len(path) - 2)
        spine = path[low] + (path[low + 1] - path[low]) * (at - low)[:, None]
        along = np.gradient(spine, axis=0)
        along /= np.linalg.norm(along, axis=1, keepdims=True)
        up = np.array(up, float)
        if abs(unit(up) @ along[0]) > 0.95:
            up = vec(0, 1, 0)
        side = np.cross(along, up)
        side /= np.linalg.norm(side, axis=1, keepdims=True)
        top = np.cross(side, along)
        b = 1 - bevel * 2
        ring = np.array([(-b, -1), (b, -1), (1, -b), (1, b), (b, 1), (-b, 1), (-1, b), (-1, -b), (-b, -1)]) / 2
        swell = 1 + self.rng.normal(size=(steps, 9, 1)) * rough * 1.5
        swell[:, 8] = swell[:, 0]
        points = spine[:, None] + (side[:, None] * ring[None, :, :1] * wide + top[:, None] * ring[None, :, 1:] * deep) * swell
        bow = self.rng.normal(size=2) * rough * min(total, 4) * 0.35
        arc = np.sin(np.linspace(0, math.pi, steps))[:, None, None]
        points = points + arc * (side[:, None] * bow[0] + top[:, None] * bow[1])
        around = np.r_[0, np.cumsum(np.linalg.norm(np.diff(ring * (wide, deep), axis=0), axis=1))]
        u0, v0 = self.rng.random(2)
        tile = TILE[mat]
        uv = np.stack(np.broadcast_arrays(around[None] / tile + u0, np.linspace(0, total, steps)[:, None] / tile + v0), -1)
        tint = self.tone() if tint is None else tint
        self.grid(mat, points, uv, tint, flip=True)
        for end, flip in ((0, True), (-1, False)):
            middle = points[end, :8].mean(0)
            disc = np.stack([np.repeat(middle[None], 9, 0), points[end]])
            uv = np.stack([np.zeros((9, 2)), ring * (wide, deep) / tile]) + (u0, v0)
            self.grid(mat, disc, uv, np.asarray(tint) * 0.85, flip=flip)
        if solid:
            self.solid_beam(path[0], path[-1], wide, deep)

    def solid_beam(self, a, b, wide, deep):
        d = b - a
        flat = math.hypot(d[0], d[1])
        if flat < 0.05:
            self.solid((a + b) / 2, (wide, deep, abs(d[2])))
        else:
            self.solid((a + b) / 2, (np.linalg.norm(d), wide, deep), math.atan2(d[1], d[0]), (0, -math.atan2(d[2], flat)))

    def block(self, mat, center, size, turn=0.0, tint=None, tilt=(0, 0), rough=0.01, bevel=0.018, solid=False):
        """A box with worn edges."""
        size, center = np.array(size, float), np.array(center, float)
        axis = int(np.argmax(size))
        a, b = np.zeros(3), np.zeros(3)
        a[axis], b[axis] = -size[axis] / 2, size[axis] / 2
        spin = rotation((tilt[0], tilt[1], turn))
        others = [i for i in range(3) if i != axis]
        up = np.zeros(3)
        up[others[1]] = 1
        self.beam([center + spin @ a, center + spin @ b], size[others[0]], size[others[1]], spin @ up, mat, tint, rough,
                  bevel=min(0.3, bevel / min(size[others[0]], size[others[1]])))
        if solid:
            self.solid(center, size, turn, tilt)

    # ------------------------------------------------------------ walls

    def wall(self, mat, a, b, low, high, thick, holes=(), tint=None, bulge=0.018, step=0.4, solid=True, top=None):
        """An upright wall from a to b (as x, y), with rectangular holes given as
        (from, to, bottom, top), measured along the wall and up from `low`.
        `top` can give a different height at each distance along."""
        a, b = np.array(a, float), np.array(b, float)
        length = np.linalg.norm(b - a)
        along = np.append((b - a) / length, 0)
        out = vec(along[1], -along[0], 0)
        tall = high - low

        def lines(size, edges):
            edges = sorted({0.0, size, *[round(e, 4) for e in edges if 0 < e < size]})
            return np.concatenate([np.linspace(p, q, max(2, int((q - p) / step) + 2))[:-1] for p, q in zip(edges, edges[1:])] + [[size]])

        us = lines(length, [e for h in holes for e in h[:2]])
        vs = lines(tall, [e for h in holes for e in h[2:]])
        rise = np.array([(top(u) - low) / tall for u in us]) if top else np.ones(len(us))
        base = vec(*a, low) + us[None, :, None] * along + vs[:, None, None] * vec(0, 0, 1) * rise[None, :, None]
        push = lumps(base, 0.9, self.rng.random() * 50) * bulge
        u, v = (us[:-1] + us[1:]) / 2, (vs[:-1] + vs[1:]) / 2
        filled = np.ones((len(v), len(u)), bool)
        for u0, u1, v0, v1 in holes:
            filled &= ~((v[:, None] > v0) & (v[:, None] < v1) & (u > u0) & (u < u1))
        tint = np.asarray(self.tone(1.0, 0.06) if tint is None else tint)
        tile = TILE[mat]
        uv = np.stack(np.broadcast_arrays(us[None] / tile, base[..., 2] / tile), -1) + (self.rng.random(), 0)
        faces = {}
        for side in (1, -1):
            points = base + out * (thick / 2 * side + push[..., None] * side)
            faces[side] = points
            verts, uvs, tints, quads = self.parts.setdefault(mat, ([], [], [], []))
            first = sum(len(p) for p in verts)
            verts.append(points.reshape(-1, 3))
            uvs.append(uv.reshape(-1, 2))
            tints.append(np.broadcast_to(tint, points.shape).reshape(-1, 3))
            j, i = np.nonzero(filled)
            n = len(us)
            k = first + j * n + i
            quad = [k, k + 1, k + n + 1, k + n]
            quads.append(np.stack(quad if side == 1 else quad[::-1], -1))
        # The thickness of the wall, seen at its ends and in the holes.
        padded = np.pad(filled, 1)
        for j in range(len(v) + 1):
            for i in range(len(u) + 1):
                if i < len(u) and padded[j, i + 1] != padded[j + 1, i + 1]:
                    self._reveal(mat, faces, (j, i), (j, i + 1), padded[j, i + 1], thick, tint)
                if j < len(v) and padded[j + 1, i] != padded[j + 1, i + 1]:
                    self._reveal(mat, faces, (j, i), (j + 1, i), padded[j + 1, i + 1], thick, tint)
        if solid:
            turn = math.atan2(along[1], along[0])
            ue = sorted({0.0, length, *[e for h in holes for e in h[:2]]})
            for p, q in zip(ue, ue[1:]):
                m = (p + q) / 2
                gaps = sorted((h[2], h[3]) for h in holes if h[0] < m < h[1])
                bottom, roof = 0.0, (top(m) - low if top else tall)
                for g0, g1 in gaps + [(roof, roof)]:
                    if g0 - bottom > 0.02:
                        c = vec(*a, low + (bottom + g0) / 2) + along * m
                        self.solid(c, (q - p, thick, g0 - bottom), turn)
                    bottom = max(bottom, g1)

    def _reveal(self, mat, faces, p, q, flip, thick, tint):
        points = np.array([[faces[1][p], faces[1][q]], [faces[-1][p], faces[-1][q]]])
        # Courses carry on round the corner on upright edges.
        z, across = points[..., 2], np.array([[0, 0], [thick, thick]])
        if abs(z[0, 1] - z[0, 0]) < 0.02:
            z = points[..., 0] + points[..., 1]
            across, z = z, across
        self.grid(mat, points, np.stack([across, z], -1) / TILE[mat], tint, flip=bool(flip))

    def gable(self, mat, a, b, low, peak, thick, tint=None, bulge=0.015, solid=True):
        """The triangle under the end of a roof."""
        a, b = np.array(a, float), np.array(b, float)
        length = np.linalg.norm(b - a)
        along = np.append((b - a) / length, 0)
        out = vec(along[1], -along[0], 0)
        rows, cols = max(3, int((peak - low) / 0.4)), max(4, int(length / 0.4))
        v = np.linspace(0, 1, rows)[:, None]
        u = 0.5 + (np.linspace(0, 1, cols)[None] - 0.5) * (1 - v * 0.985)
        base = vec(*a, low) + (u * length)[..., None] * along + (v * (peak - low))[..., None] * vec(0, 0, 1)
        push = lumps(base, 0.9, self.rng.random() * 50) * bulge
        tile = TILE[mat]
        uv = np.stack(np.broadcast_arrays(u * length / tile, base[..., 2] / tile), -1)
        tint = self.tone(1.0, 0.06) if tint is None else tint
        sheets = [base + out * (thick / 2 * side + push[..., None]) for side in (1, -1)]
        for sheet in sheets:
            self.grid(mat, sheet, uv, tint)
        # The edges, so that it is solid and has an inside and an outside.
        for edge in (np.s_[:, 0], np.s_[:, -1], np.s_[0, :], np.s_[-1, :]):
            rim = np.stack([sheet[edge] for sheet in sheets])
            self.grid(mat, rim, np.stack([uv[edge], uv[edge] + (thick / tile, 0)]), tint)
        if solid:
            for i in range(3):
                share = 1 - (i + 0.5) / 3
                c = vec(*((a + b) / 2), low + (peak - low) * (i + 0.5) / 3)
                self.solid(c, (length * share, thick, (peak - low) / 3), math.atan2(along[1], along[0]))

    def quoins(self, x, y, low, high, sx, sy, tint=(1.0, 0.95, 0.85), size=0.42):
        """Big squared stones up a corner. sx, sy: which way is outside."""
        z, turn = low, 0
        while z < high - 0.12:
            tall = min(self.rng.uniform(0.24, 0.36), high - z)
            long, short = size * self.rng.uniform(1.1, 1.4), size * self.rng.uniform(0.62, 0.8)
            w, d = (long, short) if turn % 2 else (short, long)
            out = 0.035
            self.block("ashlar", (x + sx * (out - w / 2), y + sy * (out - d / 2), z + tall / 2), (w, d, tall - 0.012),
                       0, self.tone(1.0, 0.14) * tint, rough=0.012, bevel=0.022)
            z += tall
            turn += 1

    # ------------------------------------------------------------ roofs

    def roof(self, mat, width, front, back, eaves, pitch, over=0.45, sag=0.10, thick=None, ends=0.35, rafters=True, x0=0.0, solid=True):
        """A roof with its ridge along Y. `width` is of the walls below, and
        `eaves` the height where the slope crosses the line of the walls."""
        thatch = mat == "thatch"
        thick = thick or (0.36 if thatch else 0.09)
        half, rise = width / 2, math.tan(pitch)
        run, peak = half + over, eaves + half * rise
        low = eaves - over * rise
        slope = run / math.cos(pitch)
        normal = vec(math.sin(pitch), 0, math.cos(pitch))
        y0, y1 = front - ends, back + ends
        ny = max(6, int((y1 - y0) / 0.3))
        ns = max(6, int(slope / 0.3))
        ys = np.linspace(y0, y1, ny)
        dip = -sag * np.sin(np.linspace(0, math.pi, ny)) ** 1.5
        seed = self.rng.random() * 60
        tint = self.tone(1.0, 0.10)
        tile = TILE[mat]
        rough = 0.055 if thatch else 0.018
        for sx in (1, -1):
            # From the underside of the eaves, round the lip, up to the ridge.
            s = np.r_[0.0, np.linspace(0.0, 1.0, ns)]
            lift = np.full(len(s), thick)
            lift[0] = 0.0
            if thatch:
                s = np.r_[0.10, -0.015, -0.035, 0.0, np.linspace(0.05, 1.0, ns)]
                lift = np.r_[0.0, 0.03, thick * 0.55, thick * 0.88, np.full(ns, thick)]
            along = s * slope
            x = run - along * math.cos(pitch)
            z = low + along * math.sin(pitch)
            p = np.stack([np.repeat((x + normal[0] * lift)[None], ny, 0), np.repeat(ys[:, None], len(s), 1),
                          (z + normal[2] * lift)[None] + dip[:, None] * np.clip(s, 0, 1)[None]], -1)
            p[..., 0] = np.maximum(p[..., 0], 0)
            bump = lumps(p, 0.8, seed) + 0.5 * lumps(p, 0.33, seed + 9)
            fade = np.clip(lift / thick, 0, 1)[None, :, None]
            p = p + bump[..., None] * normal * rough * fade
            if thatch:
                # Worn round at the two ends.
                near = np.minimum(np.arange(ny), np.arange(ny)[::-1])
                p = p - normal * thick * (np.array([0.30, 0.07])[np.minimum(near, 1)] * (near < 2))[:, None, None] * fade
            p[..., 0] = p[..., 0] * sx + x0
            uv = np.stack(np.broadcast_arrays(ys[:, None] / tile * sx, along[None] / tile), -1)
            self.grid(mat, p, uv, tint, flip=sx == -1)
            # Underneath, and the cut ends.
            under = np.stack([np.repeat(((run - np.linspace(0, 1, ns) * slope * math.cos(pitch)) * sx + x0)[None], ny, 0),
                              np.repeat(ys[:, None], ns, 1),
                              low + np.linspace(0, 1, ns)[None] * slope * math.sin(pitch) + dip[:, None] * np.linspace(0, 1, ns)[None]], -1)
            uv = np.stack(np.broadcast_arrays(ys[:, None] / tile, np.linspace(0, slope, ns)[None] / tile), -1)
            self.grid(mat, under, uv, tint * 0.6, flip=sx == 1)
            for k, flip in ((0, sx == 1), (-1, sx == -1)):
                outer = p[k, -ns:]
                rim = np.stack([under[k], outer])
                uv = np.stack([np.stack([np.linspace(0, slope, ns), np.full(ns, h)], -1) for h in (0, thick)]) / tile
                self.grid(mat, rim, uv[..., ::-1] if thatch else uv, tint * 0.9, flip=not flip)
            if rafters:
                for y in np.arange(front + 0.1, back, 0.85):
                    d = np.interp(y, ys, dip)
                    self.beam([(x0 + sx * (run - 0.12), y, low + 0.04), (x0 + sx * 0.04, y, peak - 0.10 + d)], 0.10, 0.12,
                              tint=self.tone(0.75))
            if solid:
                c = vec(x0 + sx * run / 2, (y0 + y1) / 2, (low + peak) / 2) + normal * (sx, 1, 1) * thick / 2
                self.solid(c, (slope, y1 - y0, thick), 0, (0, sx * pitch))
        if thatch:
            self._ridge_thatch(x0, ys, peak + thick * normal[2] / math.cos(pitch) ** 0 + thick * 0.16 + dip, pitch, tint)
        else:
            top = peak + thick / math.cos(pitch) + dip
            for y in np.arange(y0 + 0.16, y1, 0.33):
                a = np.linspace(-1.25, 1.25, 7)
                ring = lambda yy, r: np.stack([x0 + np.sin(a) * r, np.full(7, yy), np.interp(yy, ys, top) - 0.09 + np.cos(a) * r], -1)
                p = np.stack([ring(y - 0.18, 0.145), ring(y + 0.18, 0.125)])
                uv = np.stack([np.stack([a * 0.1, np.full(7, h)], -1) for h in (0.0, 0.1)]) + self.rng.random(2)
                self.grid(mat, p, uv, self.tone(1.0, 0.2) * tint)
        for y, k in ((y0 + 0.05, 0), (y1 - 0.05, -1)):
            for sx in (1, -1):
                # Boards that hold the end of the roof down.
                a = (x0 + sx * (run - 0.02), y, low - 0.02)
                self.beam([a, (x0, y, peak - 0.03 + dip[k])], 0.05, 0.17, tint=self.tone(0.8))
        return peak

    def _ridge_thatch(self, x0, ys, top, pitch, tint):
        """The thick saddle of straw along the ridge, with a scalloped edge."""
        ny = len(ys) * 3
        y = np.linspace(ys[0] - 0.03, ys[-1] + 0.03, ny)
        z = np.interp(y, ys, top)
        reach = 0.55 + 0.11 * np.abs(np.sin(y * 4.2))
        rows = []
        for t in np.linspace(-1, 1, 15):
            d = np.abs(t) * reach
            drop = np.sqrt((d * math.sin(pitch)) ** 2 + 0.05**2) - 0.05
            lip = -0.07 * (np.abs(t) > 0.98)
            rows.append(np.stack([x0 + np.sign(t) * d * math.cos(pitch), y, z + 0.05 - drop + lip], -1))
        p = np.stack(rows)
        p = p + lumps(p, 0.4, 3.0)[..., None] * vec(0, 0, 0.05)
        uv = np.stack(np.broadcast_arrays(y[None] / 2, np.abs(np.linspace(-1, 1, 15))[:, None] * -0.3), -1)
        self.grid("thatch", p, uv, tint * 0.82, flip=True)
        for sx in (1, -1):
            for d in (0.22, 0.42):
                line = [(x0 + sx * d * math.cos(pitch), yy, np.interp(yy, y, z) + 0.085 - d * math.sin(pitch)) for yy in np.linspace(y[0], y[-1], 12)]
                self.beam(line, 0.022, tint=self.tone(0.8), rough=0.05)

    # ------------------------------------------------------------ fittings

    def planks(self, center, width, height, turn=0.0, thick=0.05, straps=True, count=None, ring=True, tint=None):
        """An upright boarded door or shutter with iron straps."""
        count = count or max(2, round(width / 0.2))
        spin = rotation((0, 0, turn))
        center = np.array(center, float)
        w = width / count
        for i in range(count):
            at = center + spin @ vec(-width / 2 + w * (i + 0.5), 0, 0)
            self.block("oak", at, (w - 0.008, thick, height * self.rng.uniform(0.985, 1.0)), turn, self.tone(0.9 if tint is None else tint, 0.15), rough=0.006, bevel=0.006)
        if straps:
            for z in (-0.32, 0.32):
                for side in (1, -1):
                    at = center + spin @ vec(0, side * (thick / 2 + 0.006), z * height)
                    self.block("iron", at, (width * 0.92, 0.012, 0.055), turn, 0.10, bevel=0.003)
        if ring and straps:
            for side in (1, -1):
                self.ring(center + spin @ vec(width * 0.36, side * (thick / 2 + 0.02), 0), 0.065, 0.010, spin @ vec(0, 1, 0))

    def ring(self, center, radius, wire, axis, mat="iron", tint=0.10):
        axis = unit(np.array(axis, float))
        u = unit(np.cross(axis, vec(0.3, 0.1, 1)))
        v = np.cross(axis, u)
        a, b = np.linspace(0, math.tau, 17), np.linspace(0, math.tau, 7)
        out = np.cos(a)[:, None, None] * u + np.sin(a)[:, None, None] * v
        p = np.array(center) + out * (radius + np.cos(b)[None, :, None] * wire) + np.sin(b)[None, :, None] * axis * wire
        self.grid(mat, p, np.zeros((17, 7, 2)), tint)

    def lathe(self, mat, center, profile, sides=20, tint=None, rough=0.0, twist=0.0):
        """Something round about an upright axis, from (height, radius) pairs."""
        a = np.linspace(0, math.tau, sides + 1)
        profile = np.array(profile, float)
        wob = 1 + self.rng.normal(size=(len(profile), sides + 1, 1)) * rough
        wob[:, -1] = wob[:, 0]
        ring = np.stack([np.cos(a), np.sin(a)], -1)[None] * profile[:, 1][:, None, None] * wob
        p = np.concatenate([ring, np.repeat(profile[:, :1, None], sides + 1, 1)], -1) + np.array(center, float)
        tile = TILE[mat]
        size = profile[:, 1].max()
        run = np.r_[0, np.cumsum(np.linalg.norm(np.diff(profile, axis=0), axis=1))]
        repeat = max(1, round(math.tau * size / tile))
        uv = np.stack(np.broadcast_arrays(a[None] / math.tau * repeat, run[:, None] / tile), -1)
        self.grid(mat, p, uv, self.tone() if tint is None else tint)

    def lump(self, mat, center, size, tint=None, rough=0.12, solid=False):
        """A boulder or a heap."""
        a, b = np.linspace(0, math.tau, 15), np.linspace(0, math.pi, 9)
        d = np.stack([np.sin(b)[:, None] * np.cos(a), np.sin(b)[:, None] * np.sin(a), np.repeat(np.cos(b)[:, None], 15, 1)], -1)
        r = 1 + lumps(d, 0.7, self.rng.random() * 90) * rough * 2.5
        r[:, -1] = r[:, 0]
        p = np.array(center) + d * r[..., None] * np.array(size) / 2
        uv = np.stack(np.broadcast_arrays(a[None] / math.tau * max(size) * 2.5, b[:, None] / math.pi * max(size) * 1.5), -1) / TILE[mat]
        self.grid(mat, p, uv + self.rng.random(2), self.tone() if tint is None else tint, flip=True)
        if solid:
            self.solid(center, np.array(size) * 0.85)

    def arch(self, mat, center, radius, thick, deep, turn=0.0, tint=None, stones=9, start=0.0, stop=math.pi):
        """A round arch of wedge stones, standing on its springing line."""
        spin = rotation((0, 0, turn))
        for i in range(stones):
            a = start + (stop - start) * (np.array([i, i + 1]) + (0.02, -0.02)) / stones
            rows = []
            for r in (radius, radius + thick * self.rng.uniform(0.94, 1.08)):
                rows.append([vec(math.cos(t) * r, 0, math.sin(t) * r) for t in np.linspace(*a, 4)])
            face = np.array(rows)
            d = vec(0, deep / 2 * self.rng.uniform(0.98, 1.04), 0)
            tone = self.tone(1.0, 0.12) if tint is None else self.tone(1.0, 0.1) * tint
            place = lambda p: np.array(center) + p @ spin.T
            loop = np.concatenate([face[0], face[1][::-1], face[0][:1]])
            uv = np.stack([loop[:, 0], loop[:, 2]], -1) / TILE[mat] + self.rng.random(2)
            self.grid(mat, place(face - d), np.stack([face[..., 0], face[..., 2]], -1) / TILE[mat], tone, flip=True)
            self.grid(mat, place(face + d), np.stack([face[..., 0], face[..., 2]], -1) / TILE[mat], tone)
            self.grid(mat, place(np.stack([loop - d, loop + d])), np.stack([uv, uv + (0.1, 0.1)]), tone, flip=True)

    # ------------------------------------------------------------ finishing

    def finish(self, name, ground=True, preview=None):
        """Bakes the shading, then writes assets/models/<name>.glb."""
        for thing in list(bpy.data.objects):
            bpy.data.objects.remove(thing)
        things = []
        for mat, (verts, uvs, tints, faces) in self.parts.items():
            verts, uvs, tints, faces = (np.concatenate(x) for x in (verts, uvs, tints, faces))
            faces = outwards(verts, faces)
            mesh = bpy.data.meshes.new(mat)
            mesh.from_pydata(verts.tolist(), [], faces.tolist())
            layer = mesh.uv_layers.new(name="UVMap")
            loops = np.empty(len(mesh.loops), int)
            mesh.loops.foreach_get("vertex_index", loops)
            layer.data.foreach_set("uv", uvs[loops].astype(np.float32).ravel())
            mesh.polygons.foreach_set("use_smooth", np.ones(len(mesh.polygons), bool))
            mesh.set_sharp_from_angle(angle=math.radians(38))
            mesh.color_attributes.new("Col", "FLOAT_COLOR", "POINT")
            mesh.color_attributes.active_color_index = 0
            mesh.materials.append(material(mat, preview))
            thing = bpy.data.objects.new(mat, mesh)
            bpy.context.scene.collection.objects.link(thing)
            things.append((thing, tints))
        floor = None
        if ground:
            bpy.ops.mesh.primitive_plane_add(size=80)
            floor = bpy.context.object
        self._shade(things)
        for thing, tints in things:
            layer = thing.data.color_attributes["Col"].data
            rgba = np.empty(len(layer) * 4, np.float32)
            layer.foreach_get("color", rgba)
            rgba = rgba.reshape(-1, 4)
            rgba[:, :3] = tints * BRIGHT.get(thing.name, 1.0) * (0.12 + 0.88 * np.clip(rgba[:, :1], 0, 1) ** 0.9)
            rgba[:, 3] = 1
            layer.foreach_set("color", rgba.ravel())
        if preview:
            shots(preview, name, floor)
        if floor:
            bpy.data.objects.remove(floor)
        for i, (center, size, turn) in enumerate(self.solids):
            box = bpy.data.objects.new(f"solid{i}", cube())
            box.location, box.scale, box.rotation_euler = center, size, turn
            bpy.context.scene.collection.objects.link(box)
        for spot, at, turn in self.spots:
            mark = bpy.data.objects.new("spot_" + spot, None)
            mark.location, mark.rotation_euler = at, (0, 0, turn)
            bpy.context.scene.collection.objects.link(mark)
        path = os.path.join(MODELS, name + ".glb")
        bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", export_vertex_color="ACTIVE",
                                  export_tangents=True, export_image_format="NONE", export_animations=False)
        count = sum(len(t[0].data.loop_triangles) or len(t[0].data.polygons) * 2 for t in things)
        print(f"MADE {name}: {count} triangles, {len(self.solids)} solids, {os.path.getsize(path) // 1024} KB")

    def _shade(self, things):
        scene = bpy.context.scene
        gpu(scene)
        scene.cycles.samples = 48
        if not scene.world:
            scene.world = bpy.data.worlds.new("World")
        scene.world.light_settings.distance = 1.6
        bpy.ops.object.select_all(action="DESELECT")
        for thing, _ in things:
            thing.select_set(True)
            bpy.context.view_layer.objects.active = thing
        bpy.ops.object.bake(type="AO", target="VERTEX_COLORS")


def outwards(verts, faces):
    """Turns faces so that they all look out of the thing they are part of."""
    _, same = np.unique(verts.round(4), axis=0, return_inverse=True)
    same = same.ravel()
    bm = bmesh.new()
    points = [bm.verts.new() for _ in range(same.max() + 1)]
    for i, k in enumerate(same):
        points[k].co = verts[i]
    made = []
    for i, face in enumerate(same[faces]):
        corners = list(dict.fromkeys(face.tolist()))
        if len(corners) > 2:
            try:
                made.append((i, corners, bm.faces.new([points[c] for c in corners])))
            except ValueError:
                pass  # Exactly on top of another.
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.verts.index_update()
    faces = faces.copy()
    for i, corners, face in made:
        order = [v.index for v in face.verts]
        at = order.index(corners[0])
        if order[(at + 1) % len(order)] != corners[1]:
            faces[i] = faces[i][::-1]
    bm.free()
    return faces


def rotation(turn):
    """Matrix for turning about X, then Y, then Z."""
    (sx, sy, sz), (cx, cy, cz) = np.sin(turn), np.cos(turn)
    rx = np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]])
    ry = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    rz = np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]])
    return rz @ ry @ rx


def cube():
    mesh = bpy.data.meshes.get("solid")
    if not mesh:
        mesh = bpy.data.meshes.new("solid")
        p = [(x, y, z) for x in (-0.5, 0.5) for y in (-0.5, 0.5) for z in (-0.5, 0.5)]
        mesh.from_pydata(p, [], [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)])
    return mesh


def gpu(scene):
    scene.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    prefs.compute_device_type = "METAL"
    prefs.get_devices()
    for device in prefs.devices:
        device.use = device.type == "METAL"
    scene.cycles.device = "GPU"


def material(name, dressed):
    """Named so that the game knows it. Only dressed up for previews."""
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    if not dressed:
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    skin = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
    skin.inputs["Roughness"].default_value = 0.9
    tint = nodes.new("ShaderNodeVertexColor")
    tint.layer_name = "Col"
    times = nodes.new("ShaderNodeVectorMath")
    times.operation = "MULTIPLY"
    links.new(tint.outputs["Color"], times.inputs[0])
    links.new(times.outputs[0], skin.inputs["Base Color"])
    if name in PLAIN:
        times.inputs[1].default_value = PLAIN[name]
        return mat
    for kind, space in (("color", "sRGB"), ("normal", "Non-Color")):
        picture = nodes.new("ShaderNodeTexImage")
        picture.image = bpy.data.images.load(os.path.join(TEXTURES, f"{name}_{kind}.png"), check_existing=True)
        picture.image.colorspace_settings.name = space
        picture.image.alpha_mode = "CHANNEL_PACKED"
        if kind == "color":
            links.new(picture.outputs["Color"], times.inputs[1])
        else:
            bump = nodes.new("ShaderNodeNormalMap")
            links.new(picture.outputs["Color"], bump.inputs["Color"])
            links.new(bump.outputs[0], skin.inputs["Normal"])
    return mat


def shots(folder, name, floor):
    """Takes pictures to check the model by."""
    scene = bpy.context.scene
    if floor:
        ground = bpy.data.materials.new("floor")
        ground.use_nodes = True
        ground.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (0.09, 0.10, 0.04, 1)
        floor.data.materials.append(ground)
    world = scene.world
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.42, 0.55, 0.75, 1)
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.8
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
    sun.data.energy, sun.data.color, sun.data.angle = 4.5, (1, 0.87, 0.68), 0.01
    sun.rotation_euler = (0.95, 0.0, 0.7)
    scene.collection.objects.link(sun)
    eye = bpy.data.objects.new("eye", bpy.data.cameras.new("eye"))
    eye.data.lens = 28
    scene.collection.objects.link(eye)
    scene.camera = eye
    points = np.concatenate([np.array([v.co for v in o.data.vertices]) for o in scene.objects if o.type == "MESH" and o != floor])
    low, high = points.min(0), points.max(0)
    middle, size = (low + high) / 2, np.linalg.norm(high - low)
    scene.render.resolution_x, scene.render.resolution_y = 960, 640
    scene.render.image_settings.file_format = "PNG"
    scene.cycles.samples = 32
    scene.cycles.use_denoising = True
    from mathutils import Vector

    for i, angle in enumerate((-1.15, 0.9)):
        out = vec(math.cos(angle), math.sin(angle), 0) if i else vec(math.cos(angle), math.sin(angle), 0)
        eye.location = middle + out * size * 0.92 + vec(0, 0, max(1.7 - middle[2], -0.1 * size))
        eye.rotation_euler = (Vector(middle) - eye.location).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(folder, f"{name}-{i}.png")
        bpy.ops.render.render(write_still=True)
    for thing in (sun, eye):
        bpy.data.objects.remove(thing)
