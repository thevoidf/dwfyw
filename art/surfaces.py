"""Makes the tiling textures in assets/textures.

    blender -b --factory-startup -P art/surfaces.py -- NAME...

Each surface is built from real pieces (stones, leaves, straws) on a square
that wraps around, then looked at from straight above. That gives a colour
picture, with height in its alpha channel, and a normal map.
"""

import math
import os
import sys
import time

import bpy
import numpy as np

SIZE = 1024
OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets/textures")


# ---------------------------------------------------------------- noise


def noise(shape, cells, seed):
    """Smooth noise in 0..1 that repeats at the edges. `cells` is (across, up)."""
    lattice = np.random.default_rng(seed).random((cells[1], cells[0]))
    y = np.arange(shape[0]) / shape[0] * cells[1]
    x = np.arange(shape[1]) / shape[1] * cells[0]
    yi, xi = y.astype(int), x.astype(int)
    fade = lambda t: t * t * t * (t * (t * 6 - 15) + 10)
    fy, fx = fade(y - yi)[:, None], fade(x - xi)[None, :]
    yj, xj = (yi + 1) % cells[1], (xi + 1) % cells[0]
    top = lattice[np.ix_(yi, xi)] * (1 - fx) + lattice[np.ix_(yi, xj)] * fx
    low = lattice[np.ix_(yj, xi)] * (1 - fx) + lattice[np.ix_(yj, xj)] * fx
    return top * (1 - fy) + low * fy


def fbm(shape, cells, octaves, seed, gain=0.5):
    total, weight, amplitude = 0.0, 0.0, 1.0
    for i in range(octaves):
        total = total + amplitude * noise(shape, (cells[0] << i, cells[1] << i), seed + i)
        weight += amplitude
        amplitude *= gain
    return total / weight


def cells_of(shape, count, seed, stretch=1.0):
    """Distances to the nearest and second nearest of scattered points, and
    which point is nearest. Wraps around."""
    rng = np.random.default_rng(seed)
    points = rng.random((count, 2))
    y, x = np.mgrid[0 : shape[0], 0 : shape[1]] / shape[0]
    first = np.full(shape, 9.0)
    second = np.full(shape, 9.0)
    which = np.zeros(shape, int)
    for i, (px, py) in enumerate(points):
        dx = np.abs(x - px)
        dy = np.abs(y - py)
        d = np.hypot(np.minimum(dx, 1 - dx), np.minimum(dy, 1 - dy) * stretch)
        closer = d < first
        second = np.where(closer, first, np.minimum(second, d))
        which = np.where(closer, i, which)
        first = np.where(closer, d, first)
    return first, second, which


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def warp(image, dx, dy):
    """Shifts pixels around by dx, dy (in fractions of the tile)."""
    h, w = image.shape[:2]
    y, x = np.mgrid[0:h, 0:w]
    return image[(y + dy * h).astype(int) % h, (x + dx * w).astype(int) % w]


def mix(a, b, t):
    return np.asarray(a) * (1 - t[..., None]) + np.asarray(b) * t[..., None]


# ---------------------------------------------------------------- the stage


class Stage:
    """A square of ground, `tile` metres across, seen from above."""

    def __init__(self, tile, seed):
        self.tile = tile
        self.rng = np.random.default_rng(seed)
        for thing in list(bpy.data.objects):
            bpy.data.objects.remove(thing)
        self.material = bpy.data.materials.new("Surface")
        self.material.use_nodes = True

    def mesh(self, points, faces, colors):
        mesh = bpy.data.meshes.new("piece")
        mesh.from_pydata([tuple(p) for p in points], [], [tuple(f) for f in faces])
        layer = mesh.color_attributes.new("Col", "FLOAT_COLOR", "POINT")
        rgba = np.ones((len(points), 4), np.float32)
        rgba[:, :3] = colors
        layer.data.foreach_set("color", rgba.ravel())
        mesh.materials.append(self.material)
        mesh.polygons.foreach_set("use_smooth", np.ones(len(mesh.polygons), bool))
        return mesh

    def put(self, mesh, x, y, z=0.0, turn=(0, 0, 0), scale=(1, 1, 1), tint=(1, 1, 1), reach=0.3):
        """Places a piece, and again on the far side if it hangs over an edge."""
        t = self.tile
        x, y = x % t, y % t
        for ox in (-t, 0, t):
            for oy in (-t, 0, t):
                if -reach < x + ox < t + reach and -reach < y + oy < t + reach:
                    thing = bpy.data.objects.new("piece", mesh)
                    thing.location = (x + ox, y + oy, z)
                    thing.rotation_euler = turn
                    thing.scale = scale
                    # The object's own colour, so that both copies match.
                    thing.color = (*tint, 1)
                    bpy.context.scene.collection.objects.link(thing)

    def bed(self, height, color, res=512):
        """The ground itself, from arrays that wrap around."""
        step = height.shape[0] // res
        height, color = height[::step, ::step], color[::step, ::step]
        # A little larger than the tile, so that no edge shows.
        n = res + 9
        i = (np.arange(n) - 4) % res
        gy, gx = (np.mgrid[0:n, 0:n] - 4) / res * self.tile
        points = np.stack([gx, gy, height[np.ix_(i, i)]], -1).reshape(-1, 3)
        a = (np.arange(n - 1)[:, None] * n + np.arange(n - 1)).ravel()
        faces = np.stack([a, a + 1, a + n + 1, a + n], -1)
        mesh = self.mesh(points, faces, color[np.ix_(i, i)].reshape(-1, 3))
        thing = bpy.data.objects.new("bed", mesh)
        bpy.context.scene.collection.objects.link(thing)

    def _render(self, build, samples):
        nodes, links = self.material.node_tree.nodes, self.material.node_tree.links
        nodes.clear()
        emit = nodes.new("ShaderNodeEmission")
        links.new(emit.outputs[0], nodes.new("ShaderNodeOutputMaterial").inputs["Surface"])
        links.new(build(nodes, links), emit.inputs["Color"])
        scene = bpy.context.scene
        scene.cycles.samples = samples
        path = os.path.join(bpy.app.tempdir, "pass.exr")
        scene.render.filepath = path
        bpy.ops.render.render(write_still=True)
        image = bpy.data.images.load(path, check_existing=False)
        pixels = np.empty(SIZE * SIZE * 4, np.float32)
        image.pixels.foreach_get(pixels)
        bpy.data.images.remove(image)
        return pixels.reshape(SIZE, SIZE, 4)[..., :3]

    def shoot(self, low, high, spread=0.06):
        """Returns height (0..1 between low and high), colour, and openness."""
        scene = bpy.context.scene
        scene.render.engine = "CYCLES"
        prefs = bpy.context.preferences.addons["cycles"].preferences
        prefs.compute_device_type = "METAL"
        prefs.get_devices()
        for device in prefs.devices:
            device.use = device.type == "METAL"
        scene.cycles.device = "GPU"
        scene.cycles.use_denoising = False
        scene.render.resolution_x = scene.render.resolution_y = SIZE
        scene.render.resolution_percentage = 100
        scene.view_settings.view_transform = "Raw"
        scene.render.image_settings.file_format = "OPEN_EXR"
        scene.render.image_settings.color_depth = "32"
        camera = bpy.data.objects.new("eye", bpy.data.cameras.new("eye"))
        camera.data.type = "ORTHO"
        camera.data.ortho_scale = self.tile
        camera.location = (self.tile / 2, self.tile / 2, 5)
        scene.collection.objects.link(camera)
        scene.camera = camera

        def color(nodes, links):
            paint = nodes.new("ShaderNodeVertexColor")
            paint.layer_name = "Col"
            info = nodes.new("ShaderNodeObjectInfo")
            times = nodes.new("ShaderNodeVectorMath")
            times.operation = "MULTIPLY"
            links.new(paint.outputs["Color"], times.inputs[0])
            links.new(info.outputs["Color"], times.inputs[1])
            return times.outputs[0]

        def depth(nodes, links):
            split = nodes.new("ShaderNodeSeparateXYZ")
            links.new(nodes.new("ShaderNodeNewGeometry").outputs["Position"], split.inputs[0])
            return split.outputs["Z"]

        def openness(nodes, _):
            ao = nodes.new("ShaderNodeAmbientOcclusion")
            ao.samples = 8
            ao.inputs["Distance"].default_value = spread
            return ao.outputs["AO"]

        paint = self._render(color, 12)
        height = self._render(depth, 12)[..., 0]
        shade = self._render(openness, 16)[..., 0]
        return np.clip((height - low) / (high - low), 0, 1), paint, shade


# ---------------------------------------------------------------- saving


def write(name, pixels, srgb):
    if srgb:
        rgb = np.clip(pixels[..., :3], 0, 1)
        rgb = np.where(rgb < 0.0031308, rgb * 12.92, 1.055 * rgb ** (1 / 2.4) - 0.055)
        pixels = np.concatenate([rgb, pixels[..., 3:]], -1)
    image = bpy.data.images.new(name, SIZE, SIZE, alpha=True, float_buffer=False)
    image.alpha_mode = "CHANNEL_PACKED"
    image.colorspace_settings.name = "Non-Color"
    image.pixels.foreach_set(np.clip(pixels, 0, 1).astype(np.float32).ravel())
    image.file_format = "PNG"
    image.filepath_raw = os.path.join(OUT, name + ".png")
    image.save()


def save(name, tile, depth, height, color, shade=None, shading=0.75):
    """`depth` is how many metres height 0..1 stands for, `tile` how wide it is."""
    slope = depth / (tile / SIZE) / 2
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * slope
    dy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) * slope
    length = np.sqrt(dx**2 + dy**2 + 1)
    normal = np.stack([-dx / length, -dy / length, 1 / length, np.ones_like(dx)], -1)
    normal[..., :3] = normal[..., :3] * 0.5 + 0.5
    if shade is not None:
        color = color * (1 - shading + shading * shade[..., None])
    write(name + "_color", np.concatenate([color, height[..., None]], -1), True)
    write(name + "_normal", normal, False)
    print(f"MADE {name}: mean colour {color.mean((0, 1)).round(3)}")


# ---------------------------------------------------------------- pieces


def stone_mesh(stage, seed, boxy, rough):
    """A lump between a ball and a box, about 1 across in every direction."""
    n = 26
    rng = np.random.default_rng(seed)
    v, u = np.mgrid[0 : n + 1, 0:n]
    theta, phi = v / n * math.pi, u / n * math.tau
    d = np.stack([np.sin(theta) * np.cos(phi), np.sin(theta) * np.sin(phi), np.cos(theta)], -1)
    p = d / (np.abs(d) ** boxy).sum(-1, keepdims=True) ** (1 / boxy)
    bumps = np.zeros(p.shape[:2])
    for k in range(26):
        wave = rng.normal(size=3) * (2 + k * 0.5)
        bumps += np.sin(p @ wave + rng.random() * 7) / (2 + k * 0.5)
    p = p * (1 + rough * bumps[..., None]) * 0.5
    # A few flat faces where it was broken.
    for _ in range(5 if rough > 0.03 else 0):
        axis = rng.normal(size=3)
        axis /= np.linalg.norm(axis)
        over = np.maximum(p @ axis - rng.uniform(0.38, 0.5), 0)
        p = p - over[..., None] * axis * 0.85
    tone = 0.92 + 0.35 * bumps * rough * 4
    faces = [
        (j * n + i, (j + 1) * n + i, (j + 1) * n + (i + 1) % n, j * n + (i + 1) % n)
        for j in range(n)
        for i in range(n)
    ]
    return stage.mesh(p.reshape(-1, 3), faces, np.repeat(tone.ravel()[:, None], 3, 1))


def blade_mesh(stage, count, spread, tall, width, colors, flat=0.7):
    """A clump of grass or straw, lying over to one side or another."""
    rng = stage.rng
    points, faces, paint = [], [], []
    for _ in range(count):
        root = rng.normal(size=2) * spread
        angle = rng.random() * math.tau
        lean = np.array([math.cos(angle), math.sin(angle)])
        side = np.array([-lean[1], lean[0]]) * width * rng.uniform(0.6, 1.3)
        length = tall * rng.uniform(0.5, 1.2)
        color = np.array(colors[rng.integers(len(colors))]) * rng.uniform(0.7, 1.25)
        first = len(points)
        bend = rng.uniform(-0.4, 0.4)
        for k in range(5):
            t = k / 4
            out = root + lean * length * flat * t**1.4 + side / width * bend * length * t * t * 0.4
            z = length * (1 - flat * 0.5) * math.sin(t * math.pi * 0.62)
            w = side * (1 - t**2.2)
            points += [(*(out - w), z), (*(out + w), z + 0.0015)]
            paint += [color * (0.45 + 0.65 * t)] * 2
            if k:
                a = first + k * 2
                faces.append((a - 2, a - 1, a + 1, a))
    return stage.mesh(points, faces, paint)


def leaf_mesh(stage, kind):
    """A fallen leaf, curled up at the edges. About 1 long."""
    rng = stage.rng
    n = 40
    t = np.linspace(0, math.tau, n, endpoint=False)
    if kind == "maple":
        r = 0.30 + 0.20 * np.abs(np.cos(t * 2.5)) ** 1.6 + 0.035 * np.cos(t * 15)
    elif kind == "oak":
        r = 0.5 * np.abs(np.cos(t)) ** 1.3 + 0.20 + 0.055 * np.cos(t * 9)
    else:
        r = 0.5 / np.sqrt(np.cos(t) ** 2 + (np.sin(t) / 0.52) ** 2)
    rings = (0.0, 0.35, 0.7, 1.0)
    curl, fold = rng.uniform(0.05, 0.5), rng.uniform(0.0, 0.5)
    points, faces, paint = [], [], []
    for k in rings:
        x, y = r * np.cos(t) * k, r * np.sin(t) * k
        z = curl * (x**2 + y**2) + fold * np.abs(y) * 0.6 + rng.normal(size=n) * 0.012
        rib = np.exp(-((y / 0.025) ** 2)) * 0.3
        tone = 0.75 + 0.35 * k * rng.uniform(0.6, 1.1) + rib + rng.normal(size=n) * 0.05
        points += list(zip(x, y, z))
        paint += [(c, c, c) for c in tone]
    for j in range(len(rings) - 1):
        for i in range(n):
            k = (i + 1) % n
            faces.append((j * n + i, (j + 1) * n + i, (j + 1) * n + k, j * n + k))
    return stage.mesh(points, faces, paint)


def soil(seed, shape=(SIZE, SIZE)):
    height = fbm(shape, (5, 5), 7, seed, 0.55)
    crumbs = fbm(shape, (60, 60), 3, seed + 20)
    tone = 0.6 + 0.5 * height + 0.5 * (crumbs - 0.5)
    color = mix((0.085, 0.058, 0.036), (0.150, 0.112, 0.074), smoothstep(0.35, 0.65, height))
    return height + crumbs * 0.12, color * tone[..., None]


# ---------------------------------------------------------------- the ground


def turf():
    stage = Stage(2.0, 1)
    height, color = soil(100)
    stage.bed(height * 0.03 - 0.02, color * 0.8)
    greens = [(0.090, 0.150, 0.030), (0.120, 0.175, 0.045), (0.075, 0.120, 0.028),
              (0.150, 0.180, 0.055), (0.230, 0.195, 0.095)]
    clumps = [blade_mesh(stage, 46, 0.045, 0.13, 0.0026, greens) for _ in range(24)]
    lush = fbm((64, 64), (4, 4), 3, 130)
    for _ in range(2600):
        x, y = stage.rng.random(2) * 2.0
        rich = lush[int(y * 32) % 64, int(x * 32) % 64]
        if stage.rng.random() > smoothstep(0.25, 0.5, rich) + 0.25:
            continue
        size = stage.rng.uniform(0.6, 1.2) * (0.6 + 0.7 * rich)
        tint = stage.rng.uniform(0.8, 1.2, 3) * (0.9, 1, 0.9)
        stage.put(clumps[stage.rng.integers(24)], x, y, 0, (0, 0, stage.rng.random() * 6.3),
                  (size,) * 3, tint)
    leaves = [leaf_mesh(stage, "round") for _ in range(4)]
    for _ in range(26):
        x, y = stage.rng.random(2) * 2.0
        stage.put(leaves[stage.rng.integers(4)], x, y, 0.05, tuple(stage.rng.uniform(-0.5, 0.5, 2)) + (stage.rng.random() * 6.3,),
                  (stage.rng.uniform(0.035, 0.055),) * 3, (0.26, 0.15, 0.05))
    save("turf", 2.0, 0.12, *stage.shoot(-0.02, 0.10, 0.08))


def leaves():
    stage = Stage(2.0, 2)
    height, color = soil(200)
    stage.bed(height * 0.05 - 0.03, color * 0.7)
    shapes = [leaf_mesh(stage, k) for k in ("maple", "oak", "round") for _ in range(8)]
    colors = [(0.30, 0.095, 0.025), (0.36, 0.17, 0.04), (0.22, 0.11, 0.045), (0.15, 0.085, 0.045),
              (0.40, 0.23, 0.06), (0.12, 0.075, 0.045), (0.26, 0.055, 0.022)]
    for i in range(3400):
        x, y = stage.rng.random(2) * 2.0
        layer = i / 3400
        tilt = stage.rng.normal(size=2) * 0.35
        tint = np.array(colors[stage.rng.integers(len(colors))]) * stage.rng.uniform(0.7, 1.2)
        # The oldest, at the bottom, have gone brown.
        tint = tint * (0.45 + 0.75 * layer)
        stage.put(shapes[stage.rng.integers(len(shapes))], x, y, layer * 0.035,
                  (tilt[0], tilt[1], stage.rng.random() * 6.3), (stage.rng.uniform(0.05, 0.105),) * 3, tint)
    twig = stone_mesh(stage, 5, 2.0, 0.05)
    for _ in range(60):
        x, y = stage.rng.random(2) * 2.0
        stage.put(twig, x, y, 0.035, (0, stage.rng.normal() * 0.1, stage.rng.random() * 6.3),
                  (stage.rng.uniform(0.1, 0.32), 0.008, 0.008), (0.10, 0.07, 0.05))
    save("leaves", 2.0, 0.10, *stage.shoot(-0.02, 0.08, 0.07), shading=0.85)


def road():
    stage = Stage(2.0, 3)
    height, color = soil(300)
    worn = fbm((SIZE, SIZE), (3, 3), 4, 340)
    stage.bed(height * 0.035 + worn * 0.03 - 0.03, color * 1.45)
    lumps = [stone_mesh(stage, 30 + i, 2.6, 0.10) for i in range(14)]
    for i in range(1500):
        x, y = stage.rng.random(2) * 2.0
        size = 0.008 + 0.055 * stage.rng.random() ** 5
        tone = stage.rng.uniform(0.7, 1.25) * np.array((0.23, 0.20, 0.165))
        tone *= stage.rng.uniform(0.9, 1.1, 3)
        stage.put(lumps[i % 14], x, y, 0.003 - size * 0.12, tuple(stage.rng.random(3) * 6.3),
                  (size * 1.3, size, size * 0.75), tone)
    save("road", 2.0, 0.08, *stage.shoot(-0.03, 0.05, 0.05))


def rock():
    shape = (SIZE, SIZE)
    dx, dy = (fbm(shape, (4, 4), 5, 400) - 0.5) * 0.22, (fbm(shape, (4, 4), 5, 410) - 0.5) * 0.22
    first, second, which = cells_of(shape, 26, 420, 1.8)
    blocks = np.random.default_rng(9).random(26)[which]
    tilt = np.random.default_rng(10).normal(size=(26, 2))[which]
    y, x = np.mgrid[0:SIZE, 0:SIZE] / SIZE
    crack = smoothstep(0.0, 0.028, second - first)
    big = warp(blocks * 0.3 + crack * 0.35 + first * (tilt[..., 0] * 0.9), dx, dy)
    beds = np.abs(fbm(shape, (2, 14), 5, 430) - 0.5) * 2
    fine = fbm(shape, (12, 12), 6, 440, 0.62)
    height = big * 0.62 + (1 - beds) * 0.2 + fine * 0.42
    height = (height - height.min()) / np.ptp(height)
    color = mix((0.125, 0.118, 0.105), (0.300, 0.275, 0.235), smoothstep(0.25, 0.8, height))
    rust = smoothstep(0.52, 0.70, fbm(shape, (3, 5), 5, 450))
    color = color * (1 - rust[..., None] * (0.0, 0.14, 0.30))
    lichen = smoothstep(0.60, 0.66, fbm(shape, (9, 9), 5, 460)) * smoothstep(0.4, 0.6, height)
    color = mix(color, (0.32, 0.32, 0.24), lichen * 0.55)
    color = color * (0.55 + 0.45 * warp(crack, dx, dy) + 0.5 * (fine - 0.5))[..., None]
    save("rock", 3.0, 0.28, height, color)


def sand():
    shape = (SIZE, SIZE)
    bend = (fbm(shape, (3, 3), 3, 500) - 0.5) * 0.35
    y = np.mgrid[0:SIZE, 0:SIZE][0] / SIZE
    ripple = 0.5 + 0.5 * np.sin((y + bend) * math.tau * 14)
    broken = smoothstep(0.35, 0.65, fbm(shape, (4, 4), 3, 520))
    grain = np.random.default_rng(5).random(shape)
    height = ripple * broken * 0.4 + fbm(shape, (5, 5), 6, 530) * 0.5 + grain * 0.04
    color = mix((0.36, 0.285, 0.185), (0.47, 0.39, 0.27), smoothstep(0.2, 0.8, height))
    save("sand", 2.0, 0.035, height, color * (0.86 + 0.28 * grain[..., None]))


# ---------------------------------------------------------------- walls and roofs


def masonry(name, tile, rows, wide, joint, boxy, rough, stones, mortar, seed):
    """Stones laid in courses, in beds of mortar."""
    stage = Stage(tile, seed)
    height, _ = soil(seed + 50)
    grit = fbm((SIZE, SIZE), (50, 50), 4, seed + 60)
    stage.bed(height * 0.012 + grit * 0.006, np.asarray(mortar) * (0.55 + 0.9 * grit[..., None]))
    lumps = [stone_mesh(stage, seed * 40 + i, boxy, rough) for i in range(26)]
    talls = stage.rng.uniform(0.75, 1.3, rows)
    talls *= tile / talls.sum()
    base = 0.0
    for tall in talls:
        count = max(3, round(tile / (tall * wide)))
        widths = stage.rng.uniform(0.6, 1.5, count)
        widths *= tile / widths.sum()
        x = stage.rng.random() * tile
        for w in widths:
            # Now and then two flat stones take the place of one.
            split = stage.rng.random() < (0.22 if rough > 0.05 else 0.0)
            parts = [(0.25, 0.5), (0.75, 0.5)] if split else [(0.5, 1.0)]
            for at, share in parts:
                tone = np.array(stones[stage.rng.integers(len(stones))])
                tone = tone * stage.rng.uniform(0.78, 1.18)
                out = stage.rng.uniform(0.045, 0.075) if rough > 0.05 else stage.rng.uniform(0.050, 0.058)
                stage.put(lumps[stage.rng.integers(26)], x + w / 2, base + tall * at, 0,
                          (0, 0, stage.rng.normal() * rough * 0.7),
                          (w - joint, tall * share - joint, out * 2), tone, 0.8)
            x += w
        base += tall
    height, color, shade = stage.shoot(0.0, 0.085, 0.05)
    grain = fbm((SIZE, SIZE), (26, 26), 5, seed + 70, 0.65)
    streak = fbm((SIZE, SIZE), (7, 2), 5, seed + 80)
    color = color * (0.72 + 0.56 * grain)[..., None] * (0.8 + 0.4 * streak)[..., None]
    save(name, tile, 0.085, np.clip(height + (grain - 0.5) * 0.10, 0, 1), color, shade)


def rubble():
    stones = [(0.30, 0.265, 0.205), (0.25, 0.225, 0.185), (0.34, 0.30, 0.235), (0.22, 0.205, 0.185),
              (0.30, 0.235, 0.165)]
    masonry("rubble", 2.0, 11, 1.7, 0.016, 3.6, 0.075, stones, (0.33, 0.29, 0.22), 6)


def ashlar():
    stones = [(0.40, 0.355, 0.275), (0.36, 0.325, 0.26), (0.43, 0.385, 0.30), (0.34, 0.30, 0.235)]
    masonry("ashlar", 3.0, 9, 1.9, 0.010, 11.0, 0.018, stones, (0.36, 0.32, 0.25), 7)


def plaster():
    """Limewash over clay daub: trowelled, cracked, and gone in places."""
    shape = (SIZE, SIZE)
    dx, dy = (fbm(shape, (6, 6), 4, 800) - 0.5) * 0.10, (fbm(shape, (6, 6), 4, 810) - 0.5) * 0.10
    swipe = warp(fbm(shape, (4, 16), 4, 820), dx, dy)
    lumps = fbm(shape, (5, 5), 6, 830)
    first, second, _ = cells_of(shape, 34, 840)
    crack = 1 - smoothstep(0.0, 0.006, warp(second - first, dx, dy))
    crack = crack * smoothstep(0.50, 0.62, fbm(shape, (3, 3), 3, 850))
    bare = smoothstep(0.660, 0.685, fbm(shape, (4, 4), 6, 860, 0.6))
    straw = warp(fbm(shape, (70, 8), 2, 870), dx, dy)
    height = 0.55 + 0.22 * (swipe - 0.5) + 0.3 * (lumps - 0.5) - crack * 0.18
    height = height - bare * (0.20 - 0.14 * (straw - 0.5))
    lime = mix((0.50, 0.44, 0.335), (0.66, 0.605, 0.49), smoothstep(0.3, 0.7, lumps * 0.6 + swipe * 0.4))
    damp = smoothstep(0.48, 0.74, fbm(shape, (5, 2), 5, 880))
    lime = lime * (1 - damp[..., None] * (0.24, 0.27, 0.33))
    clay = mix((0.21, 0.145, 0.085), (0.32, 0.235, 0.14), straw)
    color = mix(lime, clay, bare) * (1 - 0.5 * crack[..., None])
    save("plaster", 2.0, 0.05, np.clip(height, 0, 1), color)


def oak():
    """Hewn oak gone grey. The grain runs up the picture."""
    shape = (SIZE, SIZE)
    y, x = np.mgrid[0:SIZE, 0:SIZE] / SIZE
    bend = (fbm(shape, (3, 2), 3, 900) - 0.5) * 0.04
    for kx, ky, r in ((0.22, 0.3, 0.05), (0.7, 0.72, 0.065), (0.52, 0.12, 0.035)):
        ox = (x - kx + 0.5) % 1 - 0.5
        oy = (y - ky + 0.5) % 1 - 0.5
        bend = bend + ox * 0.7 * np.exp(-((ox / r) ** 2) - (oy / (r * 2.4)) ** 2)
    knot = sum(np.exp(-((((x - kx + 0.5) % 1 - 0.5) / (r * 0.4)) ** 2) - ((((y - ky + 0.5) % 1 - 0.5)) / (r * 0.55)) ** 2)
               for kx, ky, r in ((0.22, 0.3, 0.05), (0.7, 0.72, 0.065), (0.52, 0.12, 0.035)))
    grain = warp(fbm(shape, (34, 2), 5, 910, 0.62), bend, 0 * bend)
    fibre = warp(fbm(shape, (150, 6), 3, 920), bend, 0 * bend)
    split = warp(fbm(shape, (16, 1), 4, 930), bend, 0 * bend)
    check = 1 - smoothstep(0.0, 0.035, np.abs(split - 0.5)) 
    check = check * smoothstep(0.50, 0.66, fbm(shape, (6, 3), 3, 940))
    hewn = fbm(shape, (3, 11), 2, 950)
    height = 0.45 + 0.35 * (grain - 0.5) + 0.12 * (fibre - 0.5) + 0.3 * (hewn - 0.5) - 0.45 * check - 0.1 * knot
    color = mix((0.105, 0.072, 0.045), (0.255, 0.195, 0.135), smoothstep(0.25, 0.75, grain * 0.75 + fibre * 0.25))
    grey = smoothstep(0.35, 0.7, fbm(shape, (4, 2), 4, 960))
    color = mix(color, color.mean(-1, keepdims=True) * (1.12, 1.06, 0.98), grey * 0.65)
    color = color * (1 - 0.75 * check - 0.55 * np.clip(knot, 0, 1))[..., None]
    save("oak", 1.2, 0.022, np.clip(height, 0, 1), color)


def thatch():
    """Bundles of straw in overlapping courses, stems running down the roof."""
    stage = Stage(2.0, 10)
    height, color = soil(1000)
    stage.bed(height * 0.01 - 0.05, color * 0.6)
    colors = [(0.30, 0.215, 0.105), (0.24, 0.175, 0.095), (0.36, 0.27, 0.145), (0.18, 0.145, 0.095),
              (0.21, 0.185, 0.135)]
    bundles = []
    for _ in range(22):
        points, faces, paint = [], [], []
        for _ in range(85):
            x = stage.rng.normal() * 0.05
            lift = 0.022 * math.exp(-((x / 0.055) ** 2)) * stage.rng.uniform(0.3, 1.0)
            length = stage.rng.uniform(0.40, 0.56)
            skew, w = stage.rng.normal() * 0.05, stage.rng.uniform(0.0016, 0.0032)
            tone = np.array(colors[stage.rng.integers(5)]) * stage.rng.uniform(0.6, 1.3)
            first = len(points)
            for k in range(4):
                t = k / 3
                # The low end sticks out over the course below.
                z = lift + 0.055 * (1 - t) + stage.rng.normal() * 0.0015
                px = x + skew * (1 - t) + stage.rng.normal() * 0.001
                py = -length * (1 - t)
                points += [(px - w, py, z - 0.001), (px, py, z + 0.0025), (px + w, py, z - 0.001)]
                paint += [tone * (0.72 + 0.38 * (1 - t))] * 3
                if k:
                    a = first + k * 3
                    faces += [(a - 3, a - 2, a + 1, a), (a - 2, a - 1, a + 2, a + 1)]
        bundles.append(stage.mesh(points, faces, paint))
    courses = 7
    for row in range(courses):
        for i in range(46):
            x = (i + stage.rng.uniform(-0.4, 0.4)) / 46 * 2.0
            y = (row + stage.rng.uniform(-0.10, 0.10)) / courses * 2.0
            tint = stage.rng.uniform(0.72, 1.2) * np.array((1, 0.98, 0.95))
            stage.put(bundles[stage.rng.integers(22)], x, y, 0, (0, 0, stage.rng.normal() * 0.05),
                      (1, stage.rng.uniform(0.85, 1.1), stage.rng.uniform(0.8, 1.2)), tint, 0.7)
    height, color, shade = stage.shoot(-0.01, 0.10, 0.06)
    moss = smoothstep(0.60, 0.70, fbm((SIZE, SIZE), (4, 4), 6, 1050, 0.6))
    color = mix(color, color.mean(-1, keepdims=True) * (0.62, 0.92, 0.32), moss * 0.7)
    save("thatch", 2.0, 0.11, height, color, shade, 0.85)


def tiles():
    """Flat clay roof tiles, hand made and none quite straight."""
    stage = Stage(2.0, 11)
    n = 9
    shapes = []
    for i in range(16):
        rng = np.random.default_rng(1100 + i)
        gy, gx = np.mgrid[0:n, 0:n] / (n - 1)
        bow, twist = rng.uniform(-0.006, 0.010), rng.normal() * 0.006
        z = bow * (4 * gx * (1 - gx)) + twist * (gx - 0.5) * (gy - 0.5) * 4 + rng.normal(size=(n, n)) * 0.0006
        # Rounded lower corners, and a worn lower edge.
        cut = 0.10 * np.maximum(np.abs(gx - 0.5) * 2 - 0.75, 0) ** 1.5 * 4
        py = gy - np.where(gy == 0, -cut - rng.random(n) * 0.012, 0)
        top = np.stack([(gx - 0.5), py, z], -1).reshape(-1, 3)
        points = np.concatenate([top, top - (0, 0, 0.012)])
        quads = [(j * n + k, j * n + k + 1, (j + 1) * n + k + 1, (j + 1) * n + k) for j in range(n - 1) for k in range(n - 1)]
        rim = [k for k in range(n)] + [j * n + n - 1 for j in range(1, n)]
        sides = [(rim[k + 1], rim[k], rim[k] + n * n, rim[k + 1] + n * n) for k in range(n - 1)]
        left = [(j * n, (j + 1) * n, (j + 1) * n + n * n, j * n + n * n) for j in range(n - 1)]
        right = [((j + 1) * n + n - 1, j * n + n - 1, j * n + n - 1 + n * n, (j + 1) * n + n - 1 + n * n) for j in range(n - 1)]
        tone = 0.9 + rng.normal(size=len(points)) * 0.05
        shapes.append(stage.mesh(points, quads + sides + left + right, np.repeat(tone[:, None], 3, 1)))
    colors = [(0.30, 0.115, 0.055), (0.25, 0.10, 0.052), (0.34, 0.145, 0.07), (0.20, 0.090, 0.055),
              (0.27, 0.135, 0.080)]
    rows, across = 14, 12
    for row in range(rows):
        for i in range(across):
            x = (i + 0.5 * (row % 2) + stage.rng.normal() * 0.02) / across * 2.0
            y = (row + stage.rng.normal() * 0.03) / rows * 2.0
            tint = np.array(colors[stage.rng.integers(5)]) * stage.rng.uniform(0.75, 1.2)
            slip = stage.rng.normal() * (0.09 if stage.rng.random() < 0.08 else 0.015)
            stage.put(shapes[stage.rng.integers(16)], x, y, 0.036, (-0.085, stage.rng.normal() * 0.012, slip),
                      (2.0 / across * 0.97, 0.30, 1), tint, 0.5)
    stage.bed(np.zeros((SIZE, SIZE)), np.full((SIZE, SIZE, 3), 0.03), 64)
    height, color, shade = stage.shoot(0.0, 0.055, 0.04)
    grain = fbm((SIZE, SIZE), (40, 40), 4, 1150, 0.65)
    dirt = smoothstep(0.45, 0.72, fbm((SIZE, SIZE), (4, 3), 6, 1160, 0.6))
    color = color * (0.75 + 0.5 * grain)[..., None]
    color = mix(color, color.mean(-1, keepdims=True) * (0.95, 1.0, 0.70), dirt * 0.6)
    save("tiles", 2.0, 0.055, np.clip(height + (grain - 0.5) * 0.05, 0, 1), color, shade)


ALL = [turf, leaves, road, rock, sand, rubble, ashlar, plaster, oak, thatch, tiles]

if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    wanted = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    for make in ALL:
        if not wanted or make.__name__ in wanted:
            begun = time.time()
            make()
            print(f"TOOK {make.__name__}: {time.time() - begun:.0f} s")
