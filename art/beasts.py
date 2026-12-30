"""Makes the animals: assets/beasts.bin and three textures.

    blender -b --factory-startup -P art/beasts.py -- [--preview DIR]

They all have the same bones, in different places. They face -Z like people,
and are baked in the same way, by `people.py`.
"""

import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import people as kit  # noqa: E402
from people import mirrored  # noqa: E402
from sculpt import *  # noqa: E402,F403

# Name and parent. The order must match that in src/beast.rs.
BONES = [
    ("hips", -1), ("spine", 0), ("chest", 1), ("neck", 2), ("head", 3), ("jaw", 4), ("tail", 0), ("tip", 6),
    ("arm_l", 2), ("fore_l", 8), ("paw_l", 9), ("arm_r", 2), ("fore_r", 11), ("paw_r", 12),
    ("thigh_l", 0), ("shin_l", 14), ("foot_l", 15), ("thigh_r", 0), ("shin_r", 17), ("foot_r", 18),
]


class Beast:
    """Where the joints are, and how thick everything is.

    `back` is hips, spine, chest, neck, head, jaw and the end of the nose, `tail`
    three points, `fore` and `hind` four points of a right leg each, from the
    body to the ground."""

    def __init__(self, back, tail, fore, hind, barrel, reach):
        self.back, self.tail, self.fore, self.hind = back, tail, fore, hind
        self.barrel, self.reach = barrel, reach
        left = lambda p: (-p[0], p[1], p[2])
        self.joints = [*back[:6], *tail[:2], *map(left, fore[:3]), *fore[:3], *map(left, hind[:3]), *hind[:3]]

    def body(self, p):
        """The trunk: oval slices along Z, as (z, y, half width, half height)."""
        rows = np.array(sorted(self.barrel), np.float32)
        z = p[..., 2]
        fine = np.linspace(rows[0, 0], rows[-1, 0], 200)
        y, rx, ry = (np.interp(z, fine, soft_line(rows[:, 0], rows[:, i], fine)) for i in (1, 2, 3))
        far = np.sqrt((p[..., 0] / rx) ** 2 + ((p[..., 1] - y) / ry) ** 2)
        side = (far - 1) * np.minimum(rx, ry) * 0.9
        return both(side, np.maximum(rows[0, 0] - z, z - rows[-1, 0]), 0.03)

    def weights(self, p):
        """Bones pull on what is near them, compared to how thick they are."""
        w = np.zeros((len(p), len(BONES)))
        b, t = self.back, self.tail
        r = self.reach
        lines = {0: ((0, b[0][1], (t[0][2] + b[0][2]) / 2), b[1], r["trunk"]), 1: (b[1], b[2], r["trunk"]), 2: (b[2], b[3], r["trunk"]),
                 3: (b[3], b[4], r["neck"]), 4: (b[4], b[6], r["head"]), 5: (b[5], (0, b[6][1] - r["head"] * 0.55, b[6][2] * 0.98 + b[5][2] * 0.02), r["head"] * 0.45),
                 6: (t[0], t[1], r["tail"]), 7: (t[1], t[2], r["tail"])}
        q = mirrored(p)
        x = p[:, 0]
        for i, (a, c, thick) in lines.items():
            w[:, i] = (thick / np.maximum(rod(p, a, c, 0.0), 0.004)) ** 5
        # What belongs to the back stays with it, high up.
        for first, leg in ((8, self.fore), (14, self.hind)):
            top = step(leg[0][1] + r["trunk"] * 0.35, leg[1][1] + (leg[0][1] - leg[1][1]) * 0.30, p[:, 1])
            low = step(leg[1][1] + 0.05, leg[1][1] - 0.05, p[:, 1])
            for k in range(3):
                pull = (r["leg"] * (1.7, 1.0, 0.8)[k] / np.maximum(rod(q, leg[k], leg[k + 1], 0.0), 0.004)) ** 5
                pull = pull * np.maximum(top, low)
                for side, own in ((0, x <= 0), (3, x > 0)):
                    w[:, first + side + k] = pull * own
            # The trunk has no say in what the feet do.
            w[:, :8] *= (1 - low * (np.abs(p[:, 2] - leg[1][2]) < r["trunk"] * 1.6))[:, None] + 1e-6
        # Nothing but the tail follows the tail.
        behind = step(t[0][2] - 0.02, t[0][2] + 0.06, p[:, 2])
        w[:, [6, 7]] *= behind[:, None]
        return w / w.sum(1, keepdims=True)


WOLF = Beast(
    [(0, .74, .36), (0, .76, .10), (0, .74, -.16), (0, .80, -.36), (0, .98, -.58), (0, .95, -.65), (0, .945, -.86)],
    [(0, .74, .52), (0, .56, .66), (0, .34, .74)],
    [(.085, .62, -.30), (.088, .44, -.23), (.088, .20, -.265), (.088, .03, -.30)],
    [(.080, .66, .40), (.098, .45, .30), (.090, .24, .52), (.090, .03, .45)],
    [(-.44, .78, .05, .08), (-.36, .72, .118, .17), (-.22, .665, .138, .195), (0, .675, .130, .172), (.2, .710, .105, .130), (.36, .715, .112, .135), (.49, .725, .080, .095), (.55, .735, .025, .035)],
    dict(trunk=.15, neck=.11, head=.08, tail=.06, leg=.045),
)
FOX = Beast(
    [(0, .36, .18), (0, .37, .05), (0, .36, -.08), (0, .39, -.18), (0, .475, -.30), (0, .458, -.335), (0, .455, -.450)],
    [(0, .36, .27), (0, .27, .42), (0, .17, .62)],
    [(.044, .30, -.15), (.046, .21, -.115), (.046, .10, -.130), (.046, .015, -.150)],
    [(.042, .32, .20), (.050, .215, .15), (.046, .115, .255), (.046, .015, .220)],
    [(-.235, .385, .025, .035), (-.18, .350, .058, .080), (-.09, .332, .066, .090), (.04, .338, .062, .078), (.15, .352, .054, .064), (.23, .356, .045, .050), (.285, .36, .015, .02)],
    dict(trunk=.072, neck=.055, head=.045, tail=.045, leg=.022),
)
LION = Beast(
    [(0, .98, .55), (0, 1.0, .18), (0, .98, -.20), (0, 1.02, -.50), (0, 1.20, -.76), (0, 1.13, -.84), (0, 1.13, -1.03)],
    [(0, .99, .80), (0, .64, .98), (0, .30, 1.10)],
    [(.135, .82, -.42), (.145, .58, -.33), (.140, .27, -.36), (.140, .05, -.42)],
    [(.125, .88, .60), (.155, .60, .46), (.140, .32, .72), (.140, .05, .63)],
    [(-.64, 1.03, .08, .12), (-.52, .95, .185, .25), (-.28, .905, .210, .268), (0, .910, .195, .235), (.28, .935, .160, .185), (.52, .950, .175, .205), (.70, .965, .130, .150), (.80, .98, .040, .055)],
    dict(trunk=.22, neck=.18, head=.14, tail=.055, leg=.075),
)
DEER = Beast(
    [(0, 1.16, .52), (0, 1.17, .15), (0, 1.13, -.22), (0, 1.20, -.48), (0, 1.66, -.72), (0, 1.60, -.80), (0, 1.565, -1.03)],
    [(0, 1.20, .70), (0, 1.12, .77), (0, 1.02, .79)],
    [(.115, .95, -.42), (.105, .74, -.34), (.095, .40, -.355), (.095, .03, -.365)],
    [(.105, 1.05, .56), (.125, .78, .42), (.105, .48, .66), (.100, .03, .60)],
    [(-.60, 1.17, .06, .10), (-.48, 1.07, .150, .225), (-.24, 1.03, .178, .245), (.08, 1.04, .180, .220), (.38, 1.09, .160, .192), (.58, 1.11, .130, .160), (.70, 1.13, .050, .070)],
    dict(trunk=.20, neck=.12, head=.09, tail=.05, leg=.048),
)

BEAR = Beast(
    [(0, .92, .52), (0, .98, .15), (0, .96, -.22), (0, 1.0, -.52), (0, 1.08, -.80), (0, 1.00, -.88), (0, .975, -1.13)],
    [(0, .94, .82), (0, .87, .89), (0, .79, .91)],
    [(.19, .80, -.42), (.205, .50, -.35), (.195, .22, -.40), (.195, .05, -.44)],
    [(.17, .82, .56), (.205, .50, .42), (.185, .24, .62), (.185, .05, .56)],
    [(-.68, 1.02, .10, .14), (-.54, .97, .235, .29), (-.28, .93, .285, .345), (0, .90, .295, .325), (.28, .91, .280, .310), (.52, .925, .255, .285), (.74, .92, .170, .200), (.86, .92, .05, .07)],
    dict(trunk=.28, neck=.21, head=.15, tail=.06, leg=.10),
)


def legs(b, q, fore, hind, paw):
    """Radii at the shoulder, elbow, wrist and ankle, and the size of a paw."""
    f, h = b.fore, b.hind
    d = rope(q, f, fore, 0.02)
    # Muscles: shoulder, thigh and calf.
    d = melt(d, egg(q, (np.array(f[0]) + f[1]) / 2 + (0, 0.02, -0.01), (fore[0] * 1.05, abs(f[0][1] - f[1][1]) * 0.85, fore[0] * 1.55)), 0.05)
    e = rope(q, h, hind, 0.02)
    e = melt(e, egg(q, (np.array(h[0]) * 0.60 + np.array(h[1]) * 0.40), (hind[0] * 1.0, abs(h[0][1] - h[1][1]) * 0.88, hind[0] * 1.55), turned(0.35, 0, 0)), 0.05)
    # The heel sticks out behind, with the tendon above it.
    e = melt(e, egg(q, np.array(h[2]) + (0, 0.012, hind[2] * 0.75), (hind[2] * 0.75, hind[2] * 1.3, hind[2] * 0.9)), 0.015)
    d = np.minimum(d, e)
    if paw:
        w, tall, long = paw
        for foot in (f[3], h[3]):
            d = melt(d, egg(q, (foot[0], tall * 0.95, foot[2] - long * 0.45), (w, tall, long)), 0.02)
            for i in range(4):
                x = foot[0] + (i - 1.5) * w * 0.50
                d = melt(d, egg(q, (x, tall * 0.72, foot[2] - long * (1.18 if i in (1, 2) else 1.02)), (w * 0.30, tall * 0.70, long * 0.42)), 0.004)
    return d


def fur(p, size, deep, seed):
    """Tufts that lie backwards and down."""
    q = np.stack([p[..., 0], p[..., 1] + 0.45 * p[..., 2], p[..., 2]], -1)
    return deep * (noise(q, (size, size * 1.2, size * 3.4), seed) + 0.6 * noise(q, (size * 0.45, size * 0.5, size * 1.6), seed + 1))


def ear(q, root, tip, wide, thick=0.55):
    """A pointed ear, hollow in front."""
    root, tip = np.array(root, float), np.array(tip, float)
    long = np.linalg.norm(tip - root)
    y = (tip - root) / long
    x = np.cross(y, (0.35, 0, -1.0))
    x /= np.linalg.norm(x)
    turn = np.stack([x, y, np.cross(x, y)], -1).astype(np.float32)
    r = (q - vec(*root)) @ turn
    # A cone pressed flat.
    d = rod(r / vec(1, 1, thick), (0, 0, 0), (0, long - wide * 0.30, 0), wide, wide * 0.30) * thick * 1.2
    front = np.sign(turn[2, 2] + 1e-9)
    hollow = egg(r, (0, long * 0.36, -front * wide * thick * 1.30), (wide * 0.58, long * 0.42, wide * thick * 0.95))
    return carve(d, hollow, 0.003)


def canine(b, p, k, skull, snout, ears, tuft, seed):
    """Wolves and foxes. `k` is how big it is, compared to a wolf."""
    q = mirrored(p)
    n, h, nose = (np.array(b.back[i]) for i in (3, 4, 6))
    d = b.body(p)
    d = melt(d, legs(b, q, [x * k for x in (.066, .042, .027, .024)], [x * k for x in (.076, .050, .026, .024)], [x * k for x in (.036, .026, .046)]), 0.03 * k)
    # A thick neck, with a ruff.
    d = melt(d, rope(p, [n + (0, -.05 * k, .06 * k), (n + h) / 2, h + (0, -.01 * k, .02 * k)], (.145 * k, .118 * k, .080 * k), 0.03 * k), 0.06 * k)
    s = h + (0, .022 * k, -.045 * k)
    d = melt(d, egg(q, s, [x * k for x in skull]), 0.03 * k)
    root = h + (0, -.005 * k, -.115 * k)
    d = melt(d, rope(q, [root, (root + nose) / 2, nose + (0, .004 * k, .012 * k)], [x * k for x in snout], 0.01 * k), 0.030 * k)
    d = melt(d, egg(q, h + np.array((.044, -.012, -.050)) * k, (.034 * k, .034 * k, .045 * k)), 0.03 * k)
    # The lower jaw, a little apart from the upper one.
    chin = nose + (0, -.025 * k, .032 * k)
    d = melt(d, rope(q, [h + np.array((0, -.046, -.06)) * k, chin], (.036 * k, .015 * k), 0.01), 0.008 * k)
    d = melt(d, egg(q, nose + (0, .008 * k, -.004 * k), (.014 * k, .011 * k, .012 * k)), 0.004 * k)
    # Sockets, with the eyes in them.
    eye = h + np.array((.040, .032, -.112)) * k
    d = carve(d, egg(q, eye + np.array((.010, 0, -.010)) * k, (.012 * k, .008 * k, .014 * k)), 0.010 * k)
    d = np.minimum(d, egg(q, eye, (.0098 * k,) * 3))
    for root_, tip, wide in ears:
        d = melt(d, ear(q, h + np.array(root_) * k, h + np.array(tip) * k, wide * k), 0.010 * k)
    t = [np.array(x) for x in b.tail]
    bush = rope(p, [t[0] - (0, 0, .05 * k), (t[0] + t[1]) / 2, t[1], (t[1] + t[2]) / 2, t[2]], [x * k for x in tuft], 0.03 * k)
    d = melt(d, bush, 0.03 * k)
    calm = step(0.02 * k, 0.16 * k, np.linalg.norm(p - (nose + root) / 2, axis=-1)) * step(0.10 * k, 0.45 * k, p[..., 1])
    ruff = np.exp(-((np.linalg.norm((p - (n * 0.6 + h * 0.4)) / (.20 * k), axis=-1)) ** 2))
    return both(d - fur(p, 0.022 * k, 0.0052 * k, seed) * calm * (1 + ruff), -p[..., 1], 0.003)


def wolf(p):
    return canine(WOLF, p, 1.0, (.072, .066, .092), (.050, .036, .026), [((.044, .075, -.020), (.064, .172, -.008), .038)], (.040, .058, .062, .056, .010), 300)


def fox(p):
    return canine(FOX, p, 0.52, (.072, .064, .088), (.044, .028, .019), [((.046, .070, -.020), (.080, .215, -.010), .044)], (.040, .080, .100, .098, .016), 310)


def lion(p):
    b, q = LION, mirrored(p)
    n, h, nose = (np.array(b.back[i]) for i in (3, 4, 6))
    d = b.body(p)
    d = melt(d, legs(b, q, (.105, .072, .054, .050), (.112, .078, .048, .046), (.066, .042, .078)), 0.05)
    d = melt(d, rope(p, [n + (0, -.06, .06), (n + h) / 2, h], (.20, .165, .120), 0.04), 0.08)
    d = melt(d, egg(q, h + (0, .030, -.060), (.102, .098, .130)), 0.04)
    # A broad muzzle, cheeks and brow.
    d = melt(d, rope(q, [h + (0, -.005, -.13), nose + (0, .022, .035)], (.062, .046), 0.01), 0.035)
    d = melt(d, egg(q, nose + (.026, -.004, .022), (.034, .030, .036)), 0.012)
    d = melt(d, egg(q, h + (.066, -.012, -.070), (.050, .052, .070)), 0.03)
    d = melt(d, rope(q, [h + (.020, .075, -.150), h + (.062, .066, -.120)], (.020, .016), 0.01), 0.018)
    d = melt(d, rope(q, [h + (0, -.066, -.08), nose + (0, -.046, .042)], (.052, .031), 0.01), 0.012)
    d = melt(d, egg(q, nose + (0, .026, -.004), (.024, .016, .016)), 0.006)
    eye = h + np.array((.052, .046, -.158))
    d = carve(d, egg(q, eye + (.006, 0, -.012), (.018, .011, .018)), 0.012)
    d = np.minimum(d, egg(q, eye, (.0145,) * 3))
    d = melt(d, carve(egg(q, h + (.098, .110, -.020), (.040, .042, .020), turned(0, -.3, 0)), egg(q, h + (.100, .108, -.044), (.026, .028, .020)), 0.006), 0.012)
    t = [np.array(x) for x in b.tail]
    d = melt(d, rope(p, [t[0] - (0, 0, .06), (t[0] + t[1]) / 2 + (0, 0, .03), t[1], t[2]], (.050, .030, .022, .018), 0.02), 0.04)
    d = np.minimum(d, egg(p, t[2] + (0, -.02, .005), (.036, .075, .036)) - fur(p, 0.02, 0.012, 330))
    # The mane, all around the face and down the chest.
    m = mane_at(p)
    d = melt(d, m, 0.012)
    calm = step(0.03, 0.20, np.linalg.norm(p - (nose + h) / 2, axis=-1))
    return both(d - fur(p, 0.030, 0.0040, 320) * calm, -p[..., 1], 0.003)


def mane_at(p):
    n, h = np.array(LION.back[3]), np.array(LION.back[4])
    m = egg(p, h + (0, -.035, .085), (.205, .235, .150))
    m = melt(m, egg(p, (n + h) / 2 + (0, -.05, .05), (.225, .285, .215)), 0.06)
    m = melt(m, egg(p, n + (0, -.17, -.08), (.135, .210, .125)), 0.07)
    # Locks hang away from the face.
    q = p - h
    round_ = np.arctan2(q[..., 0], q[..., 1] + 0.05)
    far = np.linalg.norm(q, axis=-1)
    f = np.stack([round_ * 3.2, far * 2.0, q[..., 2] * 2.6], -1)
    m = m - 0.034 * noise(f, 0.30, 340) - 0.020 * noise(f, 0.13, 341)
    # Leaves room for the face.
    return carve(m, egg(p, h + (0, .010, -.175), (.112, .125, .150)), 0.03)


def bear(p):
    b, q = BEAR, mirrored(p)
    n, h, nose = (np.array(b.back[i]) for i in (3, 4, 6))
    d = b.body(p)
    d = melt(d, legs(b, q, (.140, .112, .084, .076), (.160, .118, .078, .076), (.092, .052, .120)), 0.06)
    # The hump over the shoulders, and a neck that is hardly thinner.
    d = melt(d, egg(p, (0, 1.16, -.30), (.20, .19, .27)), 0.10)
    d = melt(d, rope(p, [n + (0, -.05, .08), (n + h) / 2 + (0, .01, 0), h + (0, 0, .03)], (.255, .205, .145), 0.04), 0.09)
    d = melt(d, egg(q, h + (0, .035, -.045), (.128, .118, .140)), 0.04)
    d = melt(d, rope(q, [h + (0, -.015, -.13), nose + (0, .020, .040)], (.074, .046), 0.01), 0.045)
    d = melt(d, egg(q, h + (.070, -.020, -.055), (.062, .066, .080)), 0.04)
    d = melt(d, rope(q, [h + (0, -.070, -.09), nose + (0, -.040, .055)], (.055, .028), 0.01), 0.014)
    d = melt(d, egg(q, nose + (0, .024, -.004), (.027, .020, .018)), 0.006)
    eye = h + np.array((.056, .040, -.158))
    d = carve(d, egg(q, eye + (.006, 0, -.012), (.014, .010, .016)), 0.012)
    d = np.minimum(d, egg(q, eye, (.0115,) * 3))
    d = melt(d, carve(egg(q, h + (.105, .135, .000), (.046, .050, .026), turned(0, -.3, 0)), egg(q, h + (.107, .134, -.026), (.029, .032, .022)), 0.006), 0.014)
    t = [np.array(x) for x in b.tail]
    d = melt(d, rope(p, [t[0] - (0, 0, .06), t[1], t[2]], (.060, .048, .022), 0.02), 0.05)
    # Claws, which never go in.
    for foot in (b.fore[3], b.hind[3]):
        for i in range(4):
            x = foot[0] + (i - 1.5) * .046
            d = melt(d, rod(q, (x, .036, foot[2] - .165), (x, .010, foot[2] - .215), .010, .003), 0.004)
    calm = step(0.03, 0.24, np.linalg.norm(p - (nose + h) / 2, axis=-1)) * step(0.05, 0.30, p[..., 1])
    return both(d - fur(p, 0.040, 0.0085, 370) * (0.25 + 0.75 * calm), -p[..., 1], 0.003)


def deer(p):
    b, q = DEER, mirrored(p)
    n, h, nose = (np.array(b.back[i]) for i in (3, 4, 6))
    d = b.body(p)
    d = melt(d, legs(b, q, (.078, .046, .027, .019), (.092, .056, .029, .020), None), 0.04)
    for foot in (b.fore[3], b.hind[3]):
        for side in (-1, 1):
            d = melt(d, rod(q, (foot[0] + side * .013, .050, foot[2]), (foot[0] + side * .015, .014, foot[2] - .034), .017, .015), 0.006)
        # Dew claws.
        d = melt(d, egg(q, (foot[0], .085, foot[2] + .022), (.018, .012, .010)), 0.006)
    d = melt(d, rope(p, [n + (0, -.10, .06), n * .55 + h * .45 + (0, -.02, .03), h + (0, -.03, .02)], (.155, .092, .066), 0.04), 0.09)
    d = melt(d, egg(q, h + (0, .012, -.055), (.056, .060, .090)), 0.03)
    d = melt(d, rope(q, [h + (0, -.010, -.12), (h * .4 + nose * .6), nose + (0, .004, .020)], (.050, .037, .030), 0.01), 0.03)
    d = melt(d, rope(q, [h + (0, -.046, -.07), nose + (0, -.023, .042)], (.034, .016), 0.01), 0.008)
    d = melt(d, egg(q, nose + (0, .004, .008), (.026, .021, .018)), 0.008)
    eye = h + np.array((.050, .018, -.095))
    d = melt(d, egg(q, eye + (-.004, .012, .004), (.016, .010, .024)), 0.010)
    d = carve(d, egg(q, eye + (.012, -.002, -.004), (.012, .010, .018)), 0.008)
    d = np.minimum(d, egg(q, eye, (.0165, .0150, .0190)))
    d = melt(d, ear(q, h + (.044, .052, -.010), h + (.205, .130, .030), .046, 0.48), 0.012)
    t = [np.array(x) for x in b.tail]
    d = melt(d, rope(p, [t[0] - (0, 0, .05), t[1], t[2]], (.045, .038, .014), 0.02), 0.03)
    # Longer hair under the neck.
    throat = np.exp(-((np.linalg.norm((p - (n * .6 + h * .4 + (0, -.05, -.06))) / vec(.10, .20, .10), axis=-1)) ** 2))
    return both(d - fur(p, 0.026, 0.0032, 350) * (1 + 3 * throat), -p[..., 1], 0.003)


def antlers(p):
    q, h = mirrored(p), np.array(DEER.back[4])
    at = lambda x, y, z: h + (x, y, z)
    beam = [at(.030, .060, -.040), at(.075, .190, .030), at(.215, .360, .110), at(.290, .560, .090), at(.255, .720, .020)]
    d = rope(q, beam, (.0190, .0165, .0150, .0125, .0050), 0.02)
    d = np.minimum(d, egg(q, beam[0], (.027, .012, .027)))
    for root, tip, r in ((0.12, at(.085, .190, -.190), .0115), (0.30, at(.150, .270, -.130), .0095), (0.55, at(.300, .420, -.060), .0105), (0.86, at(.345, .690, .110), .0100), (0.86, at(.210, .735, -.070), .0085)):
        line = np.array(beam)
        t = root * 4
        i = min(int(t), 3)
        start = line[i] + (line[i + 1] - line[i]) * (t - i)
        middle = (start + tip) / 2 + np.array((.012, -.022, -.010))
        d = melt(d, rope(q, [start, middle, tip], (r, r * 0.85, r * 0.30), 0.012), 0.010)
    return d - 0.0018 * noise(p, (.010, .05, .010), 360)


# ---------------------------------------------------------------- colours


def mix(a, b, t):
    return a * (1 - t[..., None]) + b * t[..., None]


def near(p, at, size):
    return np.exp(-((np.linalg.norm((p - vec(*at)) / size, axis=-1)) ** 2))


def eyes(c, p, eye, r, iris, slit):
    """Paints the balls of the eyes over what is there."""
    e = mirrored(p) - vec(*eye)
    ball = step(r * 1.25, r * 1.02, np.linalg.norm(e, axis=-1))
    # They look ahead and to the side.
    way = vec(0.62, 0.10, -0.78)
    side = np.arccos(np.clip((e @ way) / np.maximum(np.linalg.norm(e, axis=-1), 1e-6), -1, 1))
    tone = mix(np.broadcast_to(vec(*iris), p.shape), np.broadcast_to(vec(.012, .010, .010), p.shape), np.maximum(step(slit, slit * 0.8, side), step(0.95, 1.10, side)))
    glint = np.linalg.norm(e / r - vec(0.35, 0.62, -0.70), axis=-1)
    tone = mix(tone, np.broadcast_to(vec(.9, .9, .88), p.shape), step(0.24, 0.12, glint))
    # A dark rim around them.
    rim = np.exp(-((np.maximum(np.linalg.norm(e, axis=-1) - r, 0) / (r * 0.55)) ** 2))
    c = c * (1 - 0.75 * rim[..., None])
    return mix(c, tone, ball)


def pelt(p, k, seed):
    """Light and dark hairs next to each other."""
    s = fur(p, 0.011 * k, 1.0, seed)
    return (1 + 0.30 * s + 0.20 * rough(p, 0.12 * k, 3, seed + 5))[..., None]


def wolf_color(p):
    b, y, z = WOLF, p[..., 1], p[..., 2]
    grey, black, cream = vec(.120, .101, .082), vec(.028, .024, .022), vec(.27, .225, .17)
    back = step(.70, .88, y + 0.05 * rough(p, .07, 3, 401)) * step(-.70, -.45, z)
    c = mix(np.broadcast_to(grey, p.shape), np.broadcast_to(black, p.shape), 0.75 * back * (0.6 + 0.4 * noise(p, (.05, .05, .12), 402)))
    c = mix(c, np.broadcast_to(cream, p.shape), 0.85 * np.maximum(step(.66, .52, y) * step(.10, -.05, np.abs(p[..., 0]) - .06) , step(.50, .36, y)))
    h = np.array(b.back[4])
    c = mix(c, np.broadcast_to(cream, p.shape), 0.9 * np.maximum(near(mirrored(p), h + (.055, -.055, -.07), .055), near(p, (0, .915, -.76), (.05, .035, .12))))
    c = mix(c, np.broadcast_to(black, p.shape), 0.65 * near(p, (0, .99, -.76), (.018, .03, .10)))
    c = mix(c, np.broadcast_to(black, p.shape), 0.8 * near(p, b.tail[2], .09))
    c = c * pelt(p, 1.0, 410)
    c = mix(c, np.broadcast_to(vec(.02, .018, .018), p.shape), step(.026, .016, np.linalg.norm(p - vec(0, .953, -.864), axis=-1)))
    return eyes(c, p, h + (.040, .032, -.112), .0098, (.50, .30, .06), 0.36)


def black_wolf_color(p):
    """Like coal, with a little grey in the face and yellow eyes."""
    b, y = WOLF, p[..., 1]
    black, ash = vec(.020, .019, .021), vec(.085, .080, .078)
    c = np.broadcast_to(black, p.shape) * (0.9 + 0.5 * step(.6, .95, y + 0.05 * rough(p, .07, 3, 404)))[..., None]
    h = np.array(b.back[4])
    c = mix(c, np.broadcast_to(ash, p.shape), 0.55 * np.maximum(near(mirrored(p), h + (.055, -.055, -.07), .050), near(p, (0, .915, -.76), (.04, .030, .10))))
    c = mix(c, np.broadcast_to(ash, p.shape), 0.35 * step(.62, .52, y) * step(.42, .52, y))
    c = c * pelt(p, 1.0, 415)
    c = mix(c, np.broadcast_to(vec(.010, .010, .010), p.shape), step(.026, .016, np.linalg.norm(p - vec(0, .953, -.864), axis=-1)))
    return eyes(c, p, h + (.040, .032, -.112), .0098, (.75, .50, .06), 0.30)


def bear_color(p):
    b, y, z = BEAR, p[..., 1], p[..., 2]
    brown, dark, tan = vec(.120, .066, .034), vec(.040, .024, .016), vec(.250, .165, .095)
    c = np.broadcast_to(brown, p.shape) * (0.75 + 0.45 * step(.65, 1.15, y))[..., None]
    c = mix(c, np.broadcast_to(dark, p.shape), 0.75 * step(.55, .28, y))
    h, nose = np.array(b.back[4]), np.array(b.back[6])
    c = mix(c, np.broadcast_to(tan, p.shape), 0.45 * near(p, (0, 1.24, -.28), (.24, .14, .26)))
    c = mix(c, np.broadcast_to(tan, p.shape), 0.85 * near(p, nose + (0, .000, .085), (.075, .065, .11)))
    c = c * pelt(p, 1.3, 455)
    c = mix(c, np.broadcast_to(vec(.016, .014, .014), p.shape), step(.034, .022, np.linalg.norm((p - vec(*(nose + (0, .024, -.012)))) / vec(1.1, .85, 1), axis=-1)))
    c = mix(c, np.broadcast_to(vec(.055, .048, .040), p.shape), step(.05, .035, y) * step(-.13, -.17, np.minimum(np.abs(z - b.fore[3][2]) * -1, 0)))
    return eyes(c, p, h + (.056, .040, -.158), .0115, (.085, .040, .015), 0.55)


def fox_color(p):
    b, y, z = FOX, p[..., 1], p[..., 2]
    red, black, white = vec(.33, .105, .026), vec(.022, .018, .017), vec(.58, .53, .46)
    c = np.broadcast_to(red, p.shape) * (0.82 + 0.35 * step(.28, .42, y))[..., None]
    under = step(.315, .265, y + 0.012 * rough(p, .03, 3, 421)) * step(.06, .03, np.abs(p[..., 0]) + 0.4 * (y - .22).clip(0)) * (z < .24)
    c = mix(c, np.broadcast_to(white, p.shape), 0.9 * under)
    # Black stockings.
    c = mix(c, np.broadcast_to(black, p.shape), step(.22, .15, y) * (z < .36))
    h = np.array(b.back[4])
    c = mix(c, np.broadcast_to(white, p.shape), np.clip(near(mirrored(p), h + (.026, -.030, -.055), .024) + near(p, (0, .438, -.40), (.022, .014, .06)) + near(p, (0, .39, -.24), (.045, .055, .035)), 0, 1))
    c = mix(c, np.broadcast_to(white, p.shape), step(.53, .57, z))
    c = mix(c, np.broadcast_to(black, p.shape), 0.9 * step(h[1] + .068, h[1] + .090, y) * step(-.02, .02, z - h[2] + .015 + 0.02))
    c = c * pelt(p, 0.6, 430)
    c = mix(c, np.broadcast_to(vec(.02, .018, .018), p.shape), step(.0145, .009, np.linalg.norm(p - vec(0, .459, -.452), axis=-1)))
    return eyes(c, p, h + np.array((.040, .032, -.112)) * .52, .0051, (.45, .24, .04), 0.34)


def lion_color(p):
    b, y = LION, p[..., 1]
    sand, pale, dark = vec(.33, .205, .092), vec(.50, .385, .245), vec(.070, .036, .018)
    c = np.broadcast_to(sand, p.shape) * (0.85 + 0.25 * step(.7, 1.15, y))[..., None]
    c = mix(c, np.broadcast_to(pale, p.shape), 0.8 * step(.76, .66, y) * step(.17, .08, np.abs(p[..., 0])) * (y > .55))
    h, nose = np.array(b.back[4]), np.array(b.back[6])
    m = step(0.012, -0.006, mane_at(p))
    face = np.linalg.norm((p - vec(*(h + (0, -.01, -.10)))) / vec(1, 1, 1.2), axis=-1)
    mane = mix(np.broadcast_to(vec(.20, .100, .038), p.shape), np.broadcast_to(dark, p.shape), step(.16, .30, face + 0.05 * rough(p, .06, 3, 441)))
    c = mix(c, mane, m)
    c = mix(c, np.broadcast_to(pale, p.shape), 0.9 * np.clip(near(mirrored(p), nose + (.024, -.020, .015), .040) + near(p, nose + (0, -.055, .04), .035) + 0.7 * near(mirrored(p), h + (.050, .020, -.165), .020), 0, 1) * (1 - m))
    c = mix(c, np.broadcast_to(dark, p.shape), step(.10, .06, np.linalg.norm((p - vec(*b.tail[2])) / vec(1, 1.6, 1), axis=-1)))
    c = c * pelt(p, 1.0, 450)
    # The nose, and the line down to the mouth.
    c = mix(c, np.broadcast_to(vec(.10, .045, .040), p.shape), step(.030, .020, np.linalg.norm((p - vec(*(nose + (0, .028, -.010)))) / vec(1.1, .8, 1), axis=-1)))
    c = mix(c, np.broadcast_to(dark, p.shape), 0.8 * np.exp(-((p[..., 0] / .003) ** 2)) * step(nose[2] + .03, nose[2], p[..., 2]) * (y < nose[1] + .02) * (y > nose[1] - .035))
    return eyes(c, p, h + (.052, .046, -.158), .0145, (.52, .33, .07), 0.30)


def deer_color(p):
    b, y, z = DEER, p[..., 1], p[..., 2]
    brown, dark, pale = vec(.190, .092, .042), vec(.062, .036, .023), vec(.46, .37, .26)
    c = np.broadcast_to(brown, p.shape) * (0.80 + 0.35 * step(.8, 1.25, y))[..., None]
    c = mix(c, np.broadcast_to(dark, p.shape), 0.55 * step(.80, .45, y))
    c = mix(c, np.broadcast_to(pale, p.shape), 0.75 * step(.92, .84, y) * step(.12, .04, np.abs(p[..., 0])) * (y > .72) * (np.abs(z) < .5))
    n, h, nose = (np.array(b.back[i]) for i in (3, 4, 6))
    # Shaggier and darker around the neck, and light behind.
    c = mix(c, np.broadcast_to(dark, p.shape), 0.5 * np.clip(near(p, n * .5 + h * .5, (.14, .26, .16)), 0, 1))
    c = mix(c, np.broadcast_to(pale, p.shape), 0.9 * step(.62, .69, z + 0.02 * rough(p, .05, 2, 461)) * (y > .92) * step(.15, .10, np.abs(p[..., 0])))
    c = mix(c, np.broadcast_to(pale, p.shape), 0.7 * np.clip(near(p, nose + (0, -.030, .07), (.03, .022, .07)) + near(mirrored(p), h + (.105, .080, -.012), .035), 0, 1))
    c = c * pelt(p, 0.8, 470)
    c = mix(c, np.broadcast_to(vec(.025, .020, .020), p.shape), step(.030, .018, np.linalg.norm(p - vec(*(nose + (0, .006, -.006))), axis=-1)))
    # Hooves.
    c = mix(c, np.broadcast_to(vec(.030, .026, .024), p.shape), step(.052, .042, y))
    return eyes(c, p, h + (.050, .018, -.095), .0172, (.035, .020, .012), 0.6)


def antler_color(p):
    c = 0.30 * (1 + 0.35 * rough(p, (.012, .05, .012), 3, 480))
    tip = step(.28, .75, np.linalg.norm(p - vec(*DEER.back[4]), axis=-1))
    return c[..., None] * mix(np.broadcast_to(vec(.80, .58, .38), p.shape), np.broadcast_to(vec(1.7, 1.45, 1.1), p.shape), tip)


hairs = lambda k, seed: lambda p: fur(p, 0.010 * k, 0.0016 * k, seed) + fur(p, 0.004 * k, 0.0007 * k, seed + 3)
# The same table as that of people: shape, bump, colour, roughness, metal, paint, box, cell, triangles, sharpness.
PARTS = {
    "wolf": (wolf, hairs(1, 500), wolf_color, 0.88, 0, 0, ((-.24, -.02, -.92), (.24, 1.22, .84)), 0.0048, 5600, 1.0),
    "fox": (fox, hairs(.6, 510), fox_color, 0.86, 0, 0, ((-.13, -.01, -.49), (.13, .62, .72)), 0.0028, 4200, 1.5),
    "lion": (lion, hairs(1.2, 520), lion_color, 0.88, 0, 0, ((-.32, -.02, -1.12), (.32, 1.50, 1.22)), 0.0095, 6200, 0.85),
    "deer": (deer, hairs(.8, 530), deer_color, 0.88, 0, 0, ((-.27, -.02, -1.10), (.27, 1.86, .86)), 0.0060, 5600, 0.85),
    "blackwolf": (wolf, hairs(1, 550), black_wolf_color, 0.86, 0, 0, ((-.24, -.02, -.92), (.24, 1.22, .84)), 0.0048, 5600, 1.0),
    "bear": (bear, hairs(1.4, 560), bear_color, 0.90, 0, 0, ((-.44, -.02, -1.22), (.44, 1.50, 1.02)), 0.0095, 6200, 0.85),
    "antlers": (antlers, lambda p: 0.0008 * rough(p, (.006, .04, .006), 2, 540), antler_color, 0.60, 0, 0, ((-.40, 1.68, -.98), (.40, 2.46, -.52)), 0.0050, 1300, 0.7),
}
WHOSE = {"wolf": ("wolf",), "fox": ("fox",), "lion": ("lion",), "deer": ("deer", "antlers"), "blackwolf": ("blackwolf",), "bear": ("bear",)}
BEASTS = {"wolf": WOLF, "fox": FOX, "lion": LION, "deer": DEER, "blackwolf": WOLF, "bear": BEAR}


def weights_of(name):
    if name == "antlers":
        def stiff(p):
            w = np.zeros((len(p), len(BONES)))
            w[:, 4] = 1
            return w
        return stiff
    return BEASTS[name].weights


def export(made, file="beasts"):
    """Writes assets/beasts.bin or mounts.bin, which `src/beast.rs` reads. Little endian."""
    out = bytearray(b"BST1") + struct.pack("<II", len(BONES), len(BEASTS))
    for name, beast in BEASTS.items():
        out += struct.pack("<16sI", name.encode(), len(WHOSE[name]))
        for (_, parent), at in zip(BONES, beast.joints):
            out += struct.pack("<i3f", parent, *at)
        for part in WHOSE[name]:
            kit.weights = weights_of(part)
            out += kit.packed(part, made[part])
    path = os.path.join(kit.ROOT, f"assets/{file}.bin")
    with open(path, "wb") as f:
        f.write(out)
    print(f"MADE {file}.bin: {len(out) // 1024} KB")


def preview(made, folder, file="beasts"):
    for name, body in made.items():
        mat = bpy.data.materials.new(name)
        mat.use_nodes = True
        nodes, links = mat.node_tree.nodes, mat.node_tree.links
        skin = nodes["Principled BSDF"]
        skin.inputs["Roughness"].default_value = PARTS[name][3]
        for kind in ("color", "normal"):
            tex = nodes.new("ShaderNodeTexImage")
            tex.image = bpy.data.images.load(os.path.join(kit.ROOT, f"assets/textures/{file}_{kind}.png"), check_existing=True)
            tex.image.colorspace_settings.name = "sRGB" if kind == "color" else "Non-Color"
            if kind == "color":
                links.new(tex.outputs[0], skin.inputs["Base Color"])
            else:
                turn = nodes.new("ShaderNodeNormalMap")
                links.new(tex.outputs[0], turn.inputs["Color"])
                links.new(turn.outputs[0], skin.inputs["Normal"])
        body.data.materials.append(mat)
    for name, beast in BEASTS.items():
        shown = [made[part] for part in WHOSE[name]]
        # What is long needs more room.
        tall = max(beast.back[4][1], (beast.tail[2][2] - beast.back[6][2]) * 0.55)
        middle, head = vec(0, beast.back[4][1] * 0.62, -0.02), vec(*beast.back[4])
        picture(f"{folder}/{name}.png", shown, middle, middle + vec(1.9, 0.35, -1.5) * tall * 1.9, 50, (800, 640))
        picture(f"{folder}/{name}-face.png", shown, head - vec(0, 0, tall * 0.12), head + vec(0.55, 0.12, -1.05) * tall * 0.75, 50, (640, 640))


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    bpy.ops.wm.read_factory_settings(use_empty=True)
    kit.PARTS, kit.FILES = PARTS, "beasts"
    kit.SHAPES = {name: part[0] for name, part in PARTS.items()}
    everything = kit.build(list(PARTS))
    kit.unwrap(everything)
    kit.paint(everything)
    export(everything)
    if "--preview" in args:
        folder = args[args.index("--preview") + 1]
        os.makedirs(folder, exist_ok=True)
        preview(everything, folder)
