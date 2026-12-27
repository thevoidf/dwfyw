"""Sculpting with distances: shapes are functions that say how far away their
surface is, so that they can be melted together, carved and turned into meshes.

Points are in the game's axes: X to the right, Y up, and people face -Z.
"""

import math
import os

import bpy
import numpy as np
import openvdb

FAR = 1.0


def vec(*p):
    return np.array(p, np.float32)


def melt(a, b, k):
    """Both shapes, with the seam between them filled in over `k` metres."""
    h = np.clip(0.5 + 0.5 * (b - a) / k, 0, 1)
    return b + (a - b) * h - k * h * (1 - h)


def carve(a, b, k):
    """The first shape without the second."""
    return -melt(-a, b, k)


def both(a, b, k):
    """Only where the two shapes overlap."""
    return -melt(-a, -b, k)


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def turned(x=0.0, y=0.0, z=0.0):
    (sx, sy, sz), (cx, cy, cz) = np.sin((x, y, z)), np.cos((x, y, z))
    rx = np.array([[1, 0, 0], [0, cx, -sx], [0, sx, cx]])
    ry = np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]])
    rz = np.array([[cz, -sz, 0], [sz, cz, 0], [0, 0, 1]])
    return (rz @ ry @ rx).astype(np.float32)


def egg(p, center, radii, turn=None):
    q = p - vec(*center)
    if turn is not None:
        q = q @ turn
    r = vec(*radii)
    far = np.linalg.norm(q / r, axis=-1)
    return far * (far - 1) / np.maximum(np.linalg.norm(q / (r * r), axis=-1), 1e-6)


def rod(p, a, b, ra, rb=None):
    """A stick that may get thinner towards one end."""
    rb = ra if rb is None else rb
    a, b = vec(*a), vec(*b)
    ab = b - a
    t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1)
    return np.linalg.norm(p - a - t[..., None] * ab, axis=-1) - (ra + (rb - ra) * t)


def rope(p, points, radii, k=0.004):
    d = rod(p, points[0], points[1], radii[0], radii[1])
    for i in range(1, len(points) - 1):
        d = melt(d, rod(p, points[i], points[i + 1], radii[i], radii[i + 1]), k)
    return d


def slab(p, center, size, turn=None, soft=0.004):
    q = p - vec(*center)
    if turn is not None:
        q = q @ turn
    q = np.abs(q) - vec(*size) / 2 + soft
    return np.linalg.norm(np.maximum(q, 0), axis=-1) + np.minimum(q.max(-1), 0) - soft


def trunk(p, rows, square=2.0):
    """Something upright with oval slices: rows of (y, z, half width, half depth)."""
    rows = np.array(sorted(rows), np.float32)
    y = p[..., 1]
    fine = np.linspace(rows[0, 0], rows[-1, 0], 200)
    z, rx, rz = (np.interp(y, fine, soft_line(rows[:, 0], rows[:, i], fine)) for i in (1, 2, 3))
    u, v = np.abs(p[..., 0]) / rx, np.abs(p[..., 2] - z) / rz
    far = (u**square + v**square) ** (1 / square)
    side = (far - 1) * np.minimum(rx, rz) * 0.95
    return both(side, np.maximum(rows[0, 0] - y, y - rows[-1, 0]), 0.012)


def soft_line(x, y, at):
    """A smooth curve through points that doesn't overshoot."""
    d = np.diff(y) / np.diff(x)
    m = np.r_[d[0], np.where(d[:-1] * d[1:] > 0, 2 * d[:-1] * d[1:] / (d[:-1] + d[1:] + 1e-12), 0), d[-1]]
    i = np.clip(np.searchsorted(x, at) - 1, 0, len(x) - 2)
    h = x[i + 1] - x[i]
    t = (at - x[i]) / h
    return ((2 * t**3 - 3 * t**2 + 1) * y[i] + (t**3 - 2 * t**2 + t) * h * m[i]
            + (3 * t**2 - 2 * t**3) * y[i + 1] + (t**3 - t**2) * h * m[i + 1])


# ---------------------------------------------------------------- noise

_RNG = np.random.default_rng(1166)
_TABLE = _RNG.uniform(-1, 1, (32, 32, 32)).astype(np.float32)


def noise(p, size, seed=0):
    """Smooth, around zero. `size` may differ for each axis."""
    q = p / np.asarray(size, np.float32) + np.float32(seed * 7.31)
    i = np.floor(q).astype(np.int32)
    f = q - i
    f = f * f * (3 - 2 * f)
    i &= 31
    j = (i + 1) & 31
    x0, y0, z0, x1, y1, z1 = i[..., 0], i[..., 1], i[..., 2], j[..., 0], j[..., 1], j[..., 2]
    fx, fy, fz = f[..., 0], f[..., 1], f[..., 2]
    t = _TABLE
    a = t[x0, y0, z0] * (1 - fx) + t[x1, y0, z0] * fx
    b = t[x0, y1, z0] * (1 - fx) + t[x1, y1, z0] * fx
    c = t[x0, y0, z1] * (1 - fx) + t[x1, y0, z1] * fx
    d = t[x0, y1, z1] * (1 - fx) + t[x1, y1, z1] * fx
    return (a * (1 - fy) + b * fy) * (1 - fz) + (c * (1 - fy) + d * fy) * fz


def rough(p, size, octaves=3, seed=0):
    return sum(noise(p, np.asarray(size) / 2**i, seed + i) * 0.55**i for i in range(octaves))


# ---------------------------------------------------------------- meshes


def mesh_of(shape, low, high, cell):
    """The surface of a shape, as points and faces."""
    low, high = vec(*low), vec(*high)
    n = np.ceil((high - low) / (cell * 8)).astype(int)
    size = n * 8
    corner = low + cell * 0.5
    # Look at it from afar first, to see where there is any surface.
    block = np.stack(np.meshgrid(*(np.arange(k) for k in n), indexing="ij"), -1).reshape(-1, 3)
    middle = shape((corner + (block * 8 + 3.5) * cell).astype(np.float32))
    near = np.abs(middle) < cell * 8 * 1.6
    grid = np.repeat(np.repeat(np.repeat(np.where(middle < 0, -FAR, FAR).reshape(n), 8, 0), 8, 1), 8, 2).astype(np.float32)
    inside = np.stack(np.meshgrid(*(np.arange(8),) * 3, indexing="ij"), -1).reshape(-1, 3)
    chosen = block[near]
    for i in range(0, len(chosen), 2000):
        at = (chosen[i : i + 2000, None] * 8 + inside[None]).reshape(-1, 3)
        grid[at[:, 0], at[:, 1], at[:, 2]] = shape((corner + at * cell).astype(np.float32))
    volume = openvdb.FloatGrid(FAR)
    volume.copyFromArray(np.clip(grid, -cell * 3, cell * 3) / cell)
    points, quads = volume.convertToQuads(isovalue=0.0)
    return corner + points * cell, quads


def slope(shape, p, e):
    """Which way is out."""
    axes = np.array([(1, -1, -1), (-1, -1, 1), (-1, 1, -1), (1, 1, 1)], np.float32)
    n = sum(shape(p + a * e)[..., None] * a for a in axes)
    return n / np.maximum(np.linalg.norm(n, axis=-1, keepdims=True), 1e-9)


def to_blender(p):
    return np.stack([p[..., 0], -p[..., 2], p[..., 1]], -1)


def from_blender(p):
    return np.stack([p[..., 0], p[..., 2], -p[..., 1]], -1)


def thing(name, points, faces):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(to_blender(points).tolist(), [], faces.tolist())
    mesh.polygons.foreach_set("use_smooth", np.ones(len(mesh.polygons), bool))
    made = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(made)
    return made


def simplify(made, triangles):
    """Leaves only about that many triangles."""
    now = sum(len(p.vertices) - 2 for p in made.data.polygons)
    if now <= triangles:
        return
    change = made.modifiers.new("less", "DECIMATE")
    change.ratio = triangles / now
    bpy.context.view_layer.objects.active = made
    bpy.ops.object.modifier_apply(modifier="less")


def picture(path, things, look_at, eye, lens=50, size=(700, 800)):
    """A photo, for checking shapes by."""
    from mathutils import Vector

    scene = bpy.context.scene
    for thing_ in scene.objects:
        thing_.hide_render = thing_.type == "MESH" and thing_ not in things
    if "eye" not in bpy.data.objects:
        scene.render.engine = "CYCLES"
        prefs = bpy.context.preferences.addons["cycles"].preferences
        prefs.compute_device_type = "METAL"
        prefs.get_devices()
        for device in prefs.devices:
            device.use = device.type == "METAL"
        scene.cycles.device = "GPU"
        scene.cycles.samples = 24
        scene.cycles.use_denoising = True
        scene.view_settings.view_transform = "AgX"
        scene.world = scene.world or bpy.data.worlds.new("World")
        scene.world.use_nodes = True
        back = scene.world.node_tree.nodes["Background"].inputs
        back["Color"].default_value, back["Strength"].default_value = (0.42, 0.52, 0.68, 1), 0.7
        sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
        sun.data.energy, sun.data.color, sun.data.angle = 4.0, (1, 0.88, 0.72), 0.03
        sun.rotation_euler = (math.radians(52), 0, math.radians(142))
        scene.collection.objects.link(sun)
        scene.collection.objects.link(bpy.data.objects.new("eye", bpy.data.cameras.new("eye")))
    cam = bpy.data.objects["eye"]
    cam.data.lens, cam.data.clip_start = lens, 0.01
    a, b = to_blender(vec(*eye)), to_blender(vec(*look_at))
    cam.location = a
    cam.rotation_euler = (Vector(b) - Vector(a)).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cam
    scene.render.resolution_x, scene.render.resolution_y = size
    scene.render.image_settings.file_format = "PNG"
    scene.render.filepath = os.path.abspath(path)
    bpy.ops.render.render(write_still=True)
