"""Makes what people ride: assets/mounts.bin and three textures.

    blender -b --factory-startup -P art/mounts.py -- [--preview DIR]

They have the bones of all animals (see `beasts.py`), and four more for wings.
A donkey is a small horse with other ears, hair and colours.
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import beasts  # noqa: E402
from beasts import Beast, both, ear, egg, eyes, fur, hairs, kit, legs, melt, mix, mirrored, near, pelt  # noqa: E402
from sculpt import *  # noqa: E402,F403

# The order must match that in src/beast.rs.
BONES = beasts.BONES + [("wing_l", 2), ("span_l", 20), ("wing_r", 2), ("span_r", 22)]
SMALL = 0.78


class Mount(Beast):
    """`wing` is where the right wing begins and where it folds."""

    def __init__(self, *shape, wing=None):
        super().__init__(*shape)
        ends = wing or (self.back[2], self.back[2])
        self.joints += [(-ends[0][0], *ends[0][1:]), (-ends[1][0], *ends[1][1:]), *ends]

    def weights(self, p):
        w = super().weights(p)
        return np.c_[w, np.zeros((len(p), len(BONES) - w.shape[1]))]

    def scaled(self, k):
        points = lambda all_: [tuple(np.array(p) * k) for p in all_]
        return Mount(points(self.back), points(self.tail), points(self.fore), points(self.hind), points(self.barrel),
                     {name: r * k for name, r in self.reach.items()})


HORSE = Mount(
    [(0, 1.40, .56), (0, 1.43, .12), (0, 1.38, -.30), (0, 1.44, -.60), (0, 1.97, -1.02), (0, 1.87, -1.07), (0, 1.60, -1.44)],
    [(0, 1.44, .84), (0, 1.14, .99), (0, .72, 1.02)],
    [(.150, 1.14, -.50), (.150, .88, -.41), (.135, .47, -.43), (.135, .05, -.43)],
    [(.145, 1.26, .62), (.175, .93, .47), (.145, .56, .74), (.145, .05, .66)],
    [(-.80, 1.40, .08, .13), (-.62, 1.28, .195, .29), (-.34, 1.22, .245, .335), (.06, 1.19, .275, .325), (.40, 1.23, .265, .295), (.66, 1.29, .235, .255), (.84, 1.33, .130, .155), (.92, 1.35, .04, .05)],
    dict(trunk=.27, neck=.17, head=.13, tail=.08, leg=.065),
)
DONKEY = HORSE.scaled(SMALL)
DRAGON = Mount(
    [(0, 1.50, .95), (0, 1.56, .25), (0, 1.56, -.45), (0, 1.80, -1.05), (0, 2.68, -2.05), (0, 2.56, -2.16), (0, 2.42, -2.86)],
    [(0, 1.46, 1.55), (0, 1.02, 2.95), (0, .62, 4.60)],
    [(.42, 1.30, -.66), (.50, .92, -.42), (.46, .42, -.62), (.46, .08, -.70)],
    [(.38, 1.36, 1.02), (.54, .92, .72), (.47, .44, 1.22), (.47, .08, 1.06)],
    [(-1.35, 1.86, .17, .22), (-1.05, 1.72, .30, .37), (-.60, 1.53, .43, .50), (0, 1.45, .46, .50), (.60, 1.45, .40, .43), (1.05, 1.46, .35, .37), (1.50, 1.43, .235, .25), (1.75, 1.38, .10, .11)],
    dict(trunk=.42, neck=.26, head=.20, tail=.20, leg=.12),
    wing=((.34, 1.86, -.30), (2.20, 1.96, -.55)),
)

# ---------------------------------------------------------------- horses

CREST = [(0, 1.56, -.46), (0, 1.80, -.68), (0, 1.99, -.86), (0, 2.09, -1.00)]


def neck_of(p):
    b = HORSE
    n, h = np.array(b.back[3]), np.array(b.back[4])
    line = [n + (0, -.12, .06), n * .62 + h * .38 + (0, -.03, .03), n * .28 + h * .72 + (0, -.01, .03), h + (0, -.02, .02)]
    # Deeper than it is wide.
    return rope(p * vec(1.30, 1, 1), line, (.255, .185, .140, .108), 0.05)


def skull_of(p, q):
    h, nose = np.array(HORSE.back[4]), np.array(HORSE.back[6])
    d = egg(q, h + (0, -.010, -.050), (.080, .088, .115), turned(.6, 0, 0))
    d = melt(d, rope(q, [h + (0, -.050, -.090), h * .45 + nose * .55, nose + (0, .030, .045)], (.082, .062, .056), 0.02), 0.05)
    # Round cheeks, and the long flat bone of the nose.
    d = melt(d, egg(q, h + (.040, -.130, -.055), (.044, .098, .088), turned(.5, 0, 0)), 0.035)
    d = melt(d, rope(q, [h + (.012, .020, -.120), nose + (.010, .090, .020)], (.036, .026), 0.01), 0.03)
    d = melt(d, rope(q, [h + (0, -.165, -.100), nose + (0, -.030, .085)], (.050, .032), 0.01), 0.020)
    # Lips and nostrils.
    d = melt(d, egg(q, nose + (0, .018, .012), (.050, .046, .046)), 0.03)
    d = melt(d, egg(q, nose + (0, -.038, .040), (.034, .024, .032)), 0.012)
    d = carve(d, egg(q, nose + (.036, .040, -.018), (.012, .020, .014), turned(.4, 0, 0)), 0.012)
    eye = h + EYE
    d = melt(d, egg(q, eye + (-.012, .020, .002), (.022, .014, .036)), 0.016)
    d = carve(d, egg(q, eye + (.012, -.002, -.004), (.014, .013, .022)), 0.010)
    return np.minimum(d, egg(q, eye, (.020, .018, .023)))


EYE = np.array((.066, -.028, -.125))


def bare(p):
    """Without any long hair."""
    b, q = HORSE, mirrored(p)
    d = b.body(p)
    d = melt(d, legs(b, q, (.110, .072, .046, .036), (.135, .084, .050, .037), None), 0.06)
    # The chest and the haunches.
    d = melt(d, egg(q, (.085, 1.20, -.62), (.115, .165, .120)), 0.06)
    d = melt(d, egg(q, (.110, 1.31, .60), (.140, .180, .235)), 0.07)
    for foot in (b.fore[3], b.hind[3]):
        # Fetlock, and a hoof that gets wider.
        d = melt(d, egg(q, (foot[0], .150, foot[2] + .008), (.044, .050, .050)), 0.02)
        hoof = rod(q, (foot[0], .105, foot[2] - .012), (foot[0], .020, foot[2] - .046), .042, .062)
        d = melt(d, both(hoof, -p[..., 1], 0.004), 0.010)
    d = melt(d, neck_of(p), 0.10)
    return melt(d, skull_of(p, q), 0.035)


def hang(p, k, seed):
    """Strands that hang down."""
    return k * (noise(p, (.020, .22, .020), seed) + 0.6 * noise(p, (.009, .16, .009), seed + 1))


def mane(p, up):
    if up:
        # Short, and standing on end.
        q = p * vec(2.6, 1, 1)
        return rope(q, [np.array(c) + (0, .025, .012) for c in CREST], (.05, .075, .075, .055), 0.02) - hang(p, .008, 610)
    crest = rope(p, CREST, (0, 0, 0, 0))
    side = both(neck_of(p) - .026, np.maximum(crest - .215, -p[..., 0] - .02), 0.02)
    d = melt(side, rope(p, CREST, (.030, .038, .038, .032), 0.02), 0.02)
    h = np.array(HORSE.back[4])
    # The forelock falls between the eyes.
    d = melt(d, rope(p * vec(1, 1, 1), [h + (0, .110, -.010), h + (.006, .070, -.120), h + (.010, -.040, -.205)], (.034, .030, .010), 0.02), 0.02)
    return d - hang(p, .010, 610)


def tail_hair(p, tuft):
    t = [np.array(x) for x in HORSE.tail]
    if tuft:
        d = rope(p, [t[0] - (0, 0, .08), (t[0] + t[1]) / 2 + (0, .02, .02), t[1], t[2] + (0, .12, 0)], (.045, .030, .022, .018), 0.02)
        return melt(d, egg(p, t[2] + (0, -.02, 0), (.042, .150, .042)) - hang(p, .012, 620), 0.02)
    line = [t[0] - (0, 0, .08), (t[0] + t[1]) / 2 + (0, .04, .03), t[1], (t[1] + t[2]) / 2, t[2], t[2] - (0, .28, .02)]
    return rope(p, line, (.050, .066, .088, .092, .074, .018), 0.04) - hang(p, .016, 620)


def equine(p, long_ears):
    q, h = mirrored(p), np.array(HORSE.back[4])
    d = bare(p)
    if long_ears:
        d = melt(d, ear(q, h + (.050, .060, .000), h + (.120, .330, .030), .052, 0.5), 0.014)
    else:
        d = melt(d, ear(q, h + (.044, .062, -.010), h + (.066, .205, -.030), .036, 0.5), 0.014)
    d = melt(d, mane(p, long_ears), 0.008)
    d = melt(d, tail_hair(p, long_ears), 0.02)
    return both(d - fur(p, 0.030, 0.0016, 600), -p[..., 1], 0.003)


def horse(p):
    return equine(p, False)


def donkey(p):
    return equine(p / np.float32(SMALL), True) * SMALL


def tack(p):
    """A saddle over a blanket, and a bridle with reins."""
    q = mirrored(p)
    x, y, z = p[..., 0], p[..., 1], p[..., 2]
    body = HORSE.body(p)
    # The blanket, and the girth under the belly.
    cloth = both(body - .022, np.maximum(np.maximum(-.36 - z, z - .30), 1.12 - y), 0.012)
    girth = both(body - .014, np.abs(z + .22) - .045, 0.006)
    d = np.minimum(cloth, girth)
    top = 1.515
    seat = both(body - .050, np.maximum(np.maximum(-.29 - z, z - .22), 1.36 - y), 0.02)
    seat = melt(seat, egg(p, (0, top + .055, -.235), (.075, .085, .050), turned(-.35, 0, 0)), 0.05)
    seat = melt(seat, egg(p, (0, top + .060, .205), (.170, .080, .050), turned(.45, 0, 0)), 0.05)
    seat = melt(seat, both(body - .040, egg(q, (.27, 1.20, -.08), (.12, .20, .15)), 0.02), 0.02)
    d = np.minimum(d, seat)
    # Stirrups.
    d = np.minimum(d, slab(q, (.325, 1.05, -.10), (.012, .42, .035), turned(0, 0, .03), .004))
    ring = q - vec(.335, .775, -.10)
    ring = np.stack([ring[..., 0], ring[..., 1], ring[..., 2]], -1)
    round_ = np.linalg.norm(np.stack([np.maximum(np.abs(ring[..., 2]) - .012, 0), ring[..., 1]], -1), axis=-1) - .055
    d = np.minimum(d, np.linalg.norm(np.stack([round_, ring[..., 0]], -1), axis=-1) - .011)
    # The bridle.
    h, nose = np.array(HORSE.back[4]), np.array(HORSE.back[6])
    head = skull_of(p, q)
    way = (nose - h) / np.linalg.norm(nose - h)
    along = (p - vec(*h)) @ way.astype(np.float32)
    front = head - .008
    for at in (.33, .10):
        d = np.minimum(d, both(front, np.abs(along - at) - .013, 0.004))
    d = np.minimum(d, both(front, np.maximum(rod(q, h + (.095, .02, -.02), h + way * .34 + (.06, -.02, 0), .014), along - .35), 0.004))
    bit = h + way * .38 + (.058, -.035, .035)
    d = np.minimum(d, egg(q, bit, (.010, .024, .024)))
    reins = [bit, (.105, 1.66, -1.02), (.185, 1.60, -.72), (.150, 1.62, -.46), (.030, 1.60, -.26)]
    d = np.minimum(d, rope(q, reins, (.008,) * 5, 0.01))
    return d


def small_tack(p):
    return tack(p / np.float32(SMALL)) * SMALL


# ---------------------------------------------------------------- the dragon

NECK = [(0, 1.62, -.80), (0, 1.98, -1.28), (0, 2.36, -1.58), (0, 2.62, -1.86), (0, 2.68, -2.05)]
TAIL = [(0, 1.44, 1.30), (0, 1.30, 2.10), (0, 1.02, 2.95), (0, .76, 3.80), (0, .62, 4.60)]


def spines():
    """Where they stand along the back, which way they lean, and how tall they are."""
    line = [np.array(p, float) for p in [(0, 2.80, -1.98), (0, 2.54, -1.52), (0, 2.18, -1.10)]]
    back = [np.array(p, float) for p in [(0, 1.92, -.10), (0, 1.90, .40), (0, 1.83, 1.00), (0, 1.66, 1.50), (0, 1.47, 2.10), (0, 1.17, 2.95), (0, .86, 3.80), (0, .70, 4.35)]]
    out = []
    for part, count, tall in ((line, 6, .17), (back, 17, .20)):
        at = np.linspace(0, len(part) - 1.001, count)
        for i, t in enumerate(at):
            k = int(t)
            p = part[k] + (part[k + 1] - part[k]) * (t - k)
            along = part[k + 1] - part[k]
            along /= np.linalg.norm(along)
            up_ = np.cross(along, (1, 0, 0))
            up_ *= np.sign(up_[1])
            out.append((p, up_ + along * 0.75, tall * (1 - 0.55 * i / count)))
    return out


SPINES = spines()


def scales(p, size):
    """Rows of round plates, each lying over the next. 0 in between them."""
    along = p[..., 2] * 0.92 - p[..., 1] * 0.38
    around = np.arctan2(p[..., 0], p[..., 1] - 1.0 - 0.35 * np.maximum(-p[..., 2], 0)) * 0.55
    v = along / size
    row = np.floor(v)
    u = around / size + 0.5 * (row % 2)
    fu, fv = u - np.floor(u) - 0.5, v - row
    edge = 1 - np.clip(((np.abs(fu) * 2) ** 2.4 + (np.abs(fv - .25) * 1.25) ** 2.4), 0, 1)
    return edge * (0.65 + 0.35 * fv)


def dragon(p):
    b, q = DRAGON, mirrored(p)
    h, nose = np.array(b.back[4]), np.array(b.back[6])
    d = b.body(p)
    d = melt(d, legs(b, q, (.215, .140, .095, .085), (.255, .160, .098, .088), None), 0.10)
    d = melt(d, rope(p, NECK, (.36, .255, .205, .175, .150), 0.08), 0.14)
    d = melt(d, rope(p, TAIL, (.260, .205, .150, .098, .035), 0.08), 0.10)
    # Shoulders that move the wings.
    d = melt(d, egg(q, (.27, 1.76, -.32), (.19, .19, .34)), 0.10)
    # The head: a long wedge with brows and jowls.
    d = melt(d, egg(q, h + (0, .020, -.080), (.155, .135, .220)), 0.06)
    d = melt(d, rope(q, [h + (0, .010, -.220), h * .4 + nose * .6 + (0, .035, 0), nose + (0, .045, .060)], (.130, .100, .078), 0.02), 0.06)
    d = melt(d, egg(q, h + (.105, -.055, -.090), (.070, .085, .140)), 0.05)
    d = melt(d, rope(q, [h + (.050, .115, -.300), h + (.118, .125, -.170), h + (.140, .100, -.040)], (.030, .040, .026), 0.02), 0.03)
    d = melt(d, rope(q, [h + (0, -.130, -.140), h * .4 + nose * .6 + (0, -.085, .030), nose + (0, -.060, .110)], (.095, .062, .044), 0.02), 0.012)
    d = melt(d, egg(q, nose + (.040, .080, .030), (.034, .028, .044)), 0.02)
    d = carve(d, egg(q, nose + (.052, .084, -.004), (.015, .012, .022)), 0.010)
    eye = h + DRAGON_EYE
    d = carve(d, egg(q, eye + (.018, 0, -.012), (.022, .016, .034)), 0.016)
    d = np.minimum(d, egg(q, eye, (.026,) * 3))
    # Teeth, where the lips meet.
    for i in range(6):
        t = i / 5
        at = h * (.62 - .50 * t) + nose * (.38 + .50 * t) + (.088 - .034 * t, -.020 + .012 * t, 0)
        d = np.minimum(d, rod(q, at, at + (0, -.058 + .012 * (i % 2), 0), .013, .002))
    # Horns, and smaller ones behind the jaw.
    d = melt(d, rope(q, [h + (.085, .100, .010), h + (.150, .200, .200), h + (.190, .235, .420), h + (.185, .330, .620)], (.052, .042, .028, .005), 0.02), 0.03)
    for root, tip, r in (((.140, .010, .030), (.255, .040, .230), .032), ((.130, -.080, .010), (.220, -.120, .170), .026)):
        d = melt(d, rod(q, h + root, h + tip, r, .003), 0.02)
    for at, way, tall in SPINES:
        turn = way / np.linalg.norm(way)
        d = melt(d, rod(p * vec(1.7, 1, 1), at - turn * .04, at + turn * tall, .058, .004) * 0.8, 0.025)
    # The end of the tail is a blade.
    d = melt(d, egg(p, (0, .63, 4.68), (.165, .030, .230)), 0.04)
    # Toes and claws.
    for foot in (b.fore[3], b.hind[3]):
        d = melt(d, egg(q, (foot[0], .085, foot[2] - .06), (.125, .080, .150)), 0.05)
        for i in range(3):
            x = foot[0] + (i - 1) * .095
            end = foot[2] - (.290 if i == 1 else .250)
            d = melt(d, rod(q, (foot[0] + (i - 1) * .05, .080, foot[2] - .10), (x, .058, end), .052, .044), 0.02)
            d = np.minimum(d, rod(q, (x, .066, end - .02), (x, .012, end - .135), .030, .003))
    return both(d - 0.010 * scales(p, 0.115) * step(.03, .20, np.linalg.norm(q - vec(*eye), axis=-1)), -p[..., 1], 0.003)


DRAGON_EYE = np.array((.112, .062, -.215))

SHOULDER, WRIST = np.array(DRAGON.joints[22]), np.array(DRAGON.joints[23])
ELBOW = np.array((1.28, 1.98, .10))
TIPS = [np.array(p) for p in [(5.30, 1.92, -.05), (4.75, 1.90, 1.25), (3.55, 1.90, 2.00), (2.25, 1.90, 2.15)]]
ROOT = np.array((.24, 1.66, 1.30))


def outline():
    """The skin of the right wing from above. It hangs in curves between the fingers."""
    line = [SHOULDER, WRIST, *[WRIST + (TIPS[0] - WRIST) * t + (0, 0, -.16 * np.sin(np.pi * t)) for t in (.25, .5, .75)], TIPS[0]]
    corners = [*TIPS, ROOT]
    for a, b in zip(corners, corners[1:]):
        inward = (WRIST if b is not ROOT else (WRIST + SHOULDER) / 2) - (a + b) / 2
        for t in np.linspace(0, 1, 9)[1:]:
            line.append(a + (b - a) * t + inward * 0.22 * np.sin(np.pi * t))
    return np.array([(p[0], p[2]) for p in line], np.float32)


OUTLINE = outline()


def within(x, z):
    """How far from the edge of that, from above. Below 0 inside."""
    p = np.stack([x, z], -1)
    d = np.full(x.shape, 1e9, np.float32)
    inside = np.zeros(x.shape, bool)
    for a, b in zip(OUTLINE, np.roll(OUTLINE, -1, 0)):
        ab, ap = b - a, p - a
        t = np.clip((ap @ ab) / (ab @ ab), 0, 1)
        d = np.minimum(d, np.linalg.norm(ap - t[..., None] * ab, axis=-1))
        crosses = (a[1] > z) != (b[1] > z)
        side = x < (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1] + 1e-12) + a[0]
        inside ^= crosses & side
    return np.where(inside, -d, d)


def fingers():
    out = []
    for i, tip in enumerate(TIPS):
        bend = (WRIST + tip) / 2 + ((0, .05, -.16) if i == 0 else (.06, .05, 0))
        out.append([WRIST, bend, tip])
    return out


FINGERS = fingers()


def wings(p):
    q = mirrored(p)
    x, z = q[..., 0], q[..., 2]
    # Level with the arm in front, sinking towards the body behind.
    level = np.interp(x, (.24, .34, 1.28, 2.2, 5.3), (1.84, 1.86, 1.95, 1.94, 1.91)) - 0.13 * step(.2, 1.4, z) * step(1.6, .3, x)
    sag = 0.030 * noise(np.stack([x, x * 0, z], -1), (.55, 1, .55), 640)
    skin = np.maximum(np.abs(q[..., 1] - level - sag) - .013, within(x, z))
    d = rope(q, [SHOULDER - (.12, .02, 0), ELBOW, WRIST], (.115, .072, .055), 0.03)
    for line in FINGERS:
        d = np.minimum(d, rope(q, line, (.040, .028, .010), 0.02))
    d = melt(d, skin, 0.03)
    # A claw where it folds.
    return np.minimum(d, rope(q, [WRIST, WRIST + (.02, .06, -.13), WRIST + (.03, .02, -.22)], (.040, .026, .003), 0.01))


def wing_weights(p):
    w = np.zeros((len(p), len(BONES)))
    x = np.abs(p[:, 0])
    out = step(2.06, 2.34, x)
    chest = step(.42, .24, x) * 0.8
    for first, own in ((20, p[:, 0] <= 0), (22, p[:, 0] > 0)):
        w[:, first] = own * (1 - out) * (1 - chest)
        w[:, first + 1] = own * out
    # Along the flank the skin belongs to the body.
    behind = step(-.1, .9, p[:, 2])
    w[:, 2], w[:, 1] = chest * (1 - behind), chest * behind
    return w


def harness(p):
    """A small saddle at the root of the neck, and what holds it."""
    q, z = mirrored(p), p[..., 2]
    body = melt(DRAGON.body(p), rope(p, NECK, (.36, .255, .205, .175, .150), 0.08), 0.14)
    d = both(body - .060, np.maximum(egg(p, (0, 2.0, -.78), (.40, .42, .34)), 1.62 - p[..., 1]), 0.03)
    d = melt(d, egg(p, (0, 2.175, -.985), (.080, .095, .055), turned(-.2, 0, 0)), 0.06)
    d = melt(d, egg(p, (0, 2.075, -.510), (.190, .100, .055), turned(.4, 0, 0)), 0.06)
    for at in (-.90, -.62):
        d = np.minimum(d, both(body - .030, np.abs(z - at - .30 * (1.9 - p[..., 1]) * 0.5) - .045, 0.008))
    return d


# ---------------------------------------------------------------- colours


def flat(color, p):
    return np.broadcast_to(vec(*color), p.shape)


def horse_color(p):
    b, y, z = HORSE, p[..., 1], p[..., 2]
    bay, black, white = (.180, .072, .030), (.018, .014, .013), (.62, .58, .52)
    h, nose = np.array(b.back[4]), np.array(b.back[6])
    c = flat(bay, p) * (0.72 + 0.42 * step(.85, 1.45, y))[..., None]
    c = c * (1 + 0.22 * rough(p, .16, 2, 700))[..., None]
    # Black legs, with two white socks behind.
    c = mix(c, flat(black, p), 0.92 * step(.74, .46, y) * (z < .9))
    c = mix(c, flat(white, p), step(.31, .26, y + 0.02 * rough(p, .05, 2, 701)) * (z > .4) * (z < .9) * (p[..., 0] > 0))
    c = c * pelt(p, 0.6, 702)
    q = mirrored(p)
    c = mix(c, flat(black, p), 0.85 * near(p, nose + (0, -.010, .005), (.085, .085, .085)))
    # A blaze down the face.
    d = (p - vec(*h)) @ ((nose - h) / np.linalg.norm(nose - h)).astype(np.float32)
    face = step(.034, .020, np.abs(p[..., 0]) + 0.010 * rough(p, .05, 2, 703)) * step(.06, .11, d) * step(.50, .44, d) * (y > nose[1] + .035 + (nose[2] - z) * -0.80)
    c = mix(c, flat(white, p), face)
    hair = np.maximum(step(.012, .000, mane(p, False)), step(.02, .0, tail_hair(p, False)))
    c = mix(c, flat(black, p) * (1 + 0.8 * hang(p, 1.0, 704))[..., None], hair)
    c = mix(c, flat((.050, .043, .037), p), step(.115, .100, y))
    return eyes(c, p, h + EYE, .0215, (.040, .020, .012), 0.6)


def donkey_color(p):
    p = p / np.float32(SMALL)
    b, y, z = HORSE, p[..., 1], p[..., 2]
    grey, dark, pale = (.165, .145, .125), (.030, .025, .022), (.52, .47, .40)
    q, h, nose = mirrored(p), np.array(b.back[4]), np.array(b.back[6])
    c = flat(grey, p) * (0.85 + 0.25 * step(.9, 1.45, y))[..., None] * (1 + 0.20 * rough(p, .12, 2, 710))[..., None]
    c = mix(c, flat(pale, p), 0.85 * step(1.06, .93, y) * step(.24, .12, np.abs(p[..., 0])) * step(.80, .92, y) * step(.62, .50, np.abs(z)))
    c = mix(c, flat(pale, p), 0.95 * np.clip(near(p, nose + (0, .015, .050), (.09, .085, .10)) + 1.1 * near(q, h + EYE, .042), 0, 1))
    # The cross on every donkey's back.
    c = mix(c, flat(dark, p), 0.85 * step(.030, .014, np.abs(p[..., 0])) * step(1.42, 1.47, y) * (z > -.45))
    c = mix(c, flat(dark, p), 0.80 * step(.045, .022, np.abs(z + .36)) * step(1.10, 1.22, y))
    c = c * pelt(p, 0.9, 711)
    hair = np.maximum(step(.012, .000, mane(p, True)), step(.02, .0, tail_hair(p, True)) * step(1.0, .86, y))
    c = mix(c, flat(dark, p) * (1 + 0.8 * hang(p, 1.0, 712))[..., None], hair)
    c = mix(c, flat(dark, p), 0.8 * step(h[1] + .255, h[1] + .315, y))
    c = mix(c, flat(dark, p), 0.75 * near(p, nose + (0, .035, -.030), (.05, .03, .03)))
    c = mix(c, flat((.045, .040, .036), p), step(.115, .100, y))
    return eyes(c, p, h + EYE, .0215, (.035, .020, .012), 0.6)


def tack_color(p):
    q, y = mirrored(p), p[..., 1]
    body = HORSE.body(p)
    leather = flat((.105, .050, .022), p) * (1 + 0.35 * rough(p, .05, 3, 720))[..., None]
    blanket = flat((.150, .030, .026), p) * (1 + 0.20 * noise(p, (.006, .006, .006), 721))[..., None]
    edge = np.minimum(np.minimum(np.abs(p[..., 2] + .345), np.abs(p[..., 2] - .285)), np.abs(y - 1.14))
    blanket = mix(blanket, flat((.42, .30, .12), p), step(.026, .020, edge))
    c = mix(leather, blanket, step(.034, .030, body) * (y > 1.10) * (np.abs(p[..., 2] + .03) < .36) * (np.abs(p[..., 0]) < .315))
    iron = np.minimum(np.linalg.norm(q - vec(.335, .775, -.10), axis=-1) - .072, 1)
    return mix(c, flat((.20, .19, .18), p), step(.01, 0, iron))


def small_tack_color(p):
    c = tack_color(p / np.float32(SMALL))
    # An older blanket, of undyed wool.
    red = step(.6, .8, c[..., 0] / np.maximum(c.sum(-1), 1e-4)) * (c[..., 0] < .3)
    return mix(c, flat((.16, .14, .10), p), red)


def dragon_color(p):
    q, y, z = mirrored(p), p[..., 1], p[..., 2]
    h, nose = np.array(DRAGON.back[4]), np.array(DRAGON.back[6])
    red, dark, gold = (.155, .022, .014), (.026, .012, .012), (.42, .24, .085)
    c = mix(flat(red, p), flat(dark, p), 0.75 * step(.0, .9, 0.5 + rough(p, .5, 3, 730)))
    # The belly and throat are lighter, in broad plates.
    middle = np.interp(z, (-2.9, -2.05, -1.58, -1.28, -.8, 0, 1.0, 2.1, 3.0, 4.6), (2.36, 2.56, 2.27, 1.86, 1.42, 1.24, 1.26, 1.20, .96, .60))
    under = step(.06, -.06, y - middle) * step(.40, .26, q[..., 0]) * (y > np.interp(z, (-3, -1.2, -.8, 1.5, 4.7), (1.6, 1.2, .85, .85, .40)))
    plates = 0.70 + 0.45 * ((z * 7.5 + y * 2.5) % 1.0)
    c = c * (0.35 + 1.05 * scales(p, 0.115))[..., None]
    c = mix(c, flat(gold, p) * plates[..., None], 0.85 * under)
    bone = flat((.27, .22, .155), p) * (1 + 0.4 * rough(p, (.03, .03, .2), 3, 731))[..., None]
    horns = np.minimum(rope(q, [h + (.150, .200, .200), h + (.190, .235, .420), h + (.185, .330, .620)], (.05, .036, .015), 0.02), rod(q, h + (.19, .02, .11), h + (.255, .040, .230), .03, .012))
    horns = np.minimum(horns, rod(q, h + (.17, -.10, .08), h + (.220, -.120, .170), .03, .012))
    c = mix(c, bone, step(.02, .0, horns))
    for at, way, tall in SPINES:
        turn = way / np.linalg.norm(way)
        c = mix(c, flat(dark, p) * 1.2, 0.9 * step(.03, .0, rod(p, at + turn * tall * .35, at + turn * tall, .035, .012)))
    # Claws and teeth.
    claws = (y < .10) * step(-.33, -.37, np.minimum(np.abs(z - DRAGON.fore[3][2] + .33), np.abs(z - DRAGON.hind[3][2] + .33)) * -1 - .27)
    c = mix(c, bone * 0.5, claws * 1.0)
    for i in range(6):
        t = i / 5
        at = h * (.62 - .50 * t) + nose * (.38 + .50 * t) + (.088 - .034 * t, -.020 + .012 * t, 0)
        c = mix(c, flat((.62, .56, .44), p), step(.010, .002, rod(q, at + (0, -.022, 0), at + (0, -.058, 0), .011, .004)))
    return eyes(c, p, h + DRAGON_EYE, .0265, (.85, .42, .03), 0.16)


def wing_color(p):
    q = mirrored(p)
    skin = flat((.150, .040, .022), p) * (1 + 0.45 * rough(p, (.30, .3, .30), 4, 740))[..., None]
    arms = rope(q, [SHOULDER, ELBOW, WRIST], (.115, .072, .055), 0.03)
    for line in FINGERS:
        arms = np.minimum(arms, rope(q, line, (.042, .030, .012), 0.02))
    # Veins, and tatters of darker skin along the edge.
    veins = np.abs(noise(p, (.22, .5, .34), 741)) + 0.6 * np.abs(noise(p, (.10, .5, .15), 742))
    skin = mix(skin, flat((.050, .012, .010), p), 0.6 * step(.13, .02, veins))
    skin = mix(skin, flat((.045, .014, .012), p), 0.7 * step(-.25, .0, within(q[..., 0], q[..., 2])))
    return mix(skin, flat((.080, .014, .011), p), step(.035, .0, arms))


def harness_color(p):
    c = flat((.085, .042, .020), p) * (1 + 0.40 * rough(p, .07, 3, 750))[..., None]
    return mix(c, flat((.30, .20, .08), p), 0.8 * step(.010, .004, np.abs(np.linalg.norm((p - vec(0, 2.0, -.78)) / vec(.40, .42, .34), axis=-1) - .90)))


hide = lambda k, seed: lambda p: 0.0014 * k * rough(p, .012 * k, 3, seed)
# See `beasts.py`: shape, bump, colour, roughness, metal, paint, box, cell, triangles, sharpness.
PARTS = {
    "horse": (horse, hairs(.7, 760), horse_color, 0.72, 0, 0, ((-.36, -.02, -1.56), (.36, 2.26, 1.20)), 0.0085, 7600, 0.85),
    "tack": (tack, hide(1, 762), tack_color, 0.62, 0, 0, ((-.40, .68, -1.56), (.40, 2.12, .34)), 0.0060, 4200, 0.75),
    "donkey": (donkey, hairs(1, 764), donkey_color, 0.90, 0, 0, ((-.29, -.02, -1.22), (.29, 1.86, .92)), 0.0070, 6600, 0.85),
    "smalltack": (small_tack, hide(1, 766), small_tack_color, 0.75, 0, 0, ((-.32, .53, -1.22), (.32, 1.66, .27)), 0.0048, 3600, 0.75),
    "dragon": (dragon, hide(3, 768), dragon_color, 0.52, 0, 0, ((-.80, -.02, -3.02), (.80, 3.12, 4.98)), 0.0170, 13000, 0.50),
    "wings": (wings, hide(4, 770), wing_color, 0.62, 0, 0, ((-5.40, 1.50, -.86), (5.40, 2.14, 2.26)), 0.0130, 5200, 0.30),
    "harness": (harness, hide(1.5, 772), harness_color, 0.66, 0, 0, ((-.62, .80, -1.60), (.62, 2.36, -.10)), 0.0110, 2200, 0.55),
}
WHOSE = {"donkey": ("donkey", "smalltack"), "horse": ("horse", "tack"), "dragon": ("dragon", "wings", "harness")}
MOUNTS = {"donkey": DONKEY, "horse": HORSE, "dragon": DRAGON}


def weights_of(name):
    if name == "wings":
        return wing_weights
    if name in ("tack", "smalltack"):
        def saddled(p):
            """The saddle stays in one piece, and the bridle goes with the head."""
            k = SMALL if name == "smalltack" else 1.0
            w = (DONKEY if name == "smalltack" else HORSE).weights(p)
            back = np.zeros_like(w)
            back[:, 1], back[:, 2] = 0.5, 0.5
            on = step(-.60 * k, -.44 * k, p[:, 2])[:, None]
            bridle = np.zeros_like(w)
            bridle[:, 4] = 1
            ahead = step(-.98 * k, -1.04 * k, p[:, 2])[:, None]
            return (w * (1 - ahead) + bridle * ahead) * (1 - on) + back * on
        return saddled
    if name == "harness":
        def tied(p):
            w = np.zeros((len(p), len(BONES)))
            w[:, 2] = 1
            return w
        return tied
    return MOUNTS[name].weights


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    only = args[args.index("--only") + 1].split(",") if "--only" in args else list(MOUNTS)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    # `beasts.py` does the rest, with these animals instead of its own.
    beasts.PARTS, beasts.WHOSE, beasts.BEASTS, beasts.BONES = PARTS, WHOSE, {name: MOUNTS[name] for name in only}, BONES
    beasts.weights_of = weights_of
    kit.PARTS, kit.FILES = PARTS, "mounts"
    kit.SHAPES = {name: part[0] for name, part in PARTS.items()}
    made = kit.build([part for name in only for part in WHOSE[name]])
    if "--shape" not in args:
        kit.unwrap(made)
        kit.paint(made)
        if only == list(MOUNTS):
            beasts.export(made, "mounts")
    if "--preview" in args:
        folder = args[args.index("--preview") + 1]
        os.makedirs(folder, exist_ok=True)
        beasts.preview(made, folder, "mounts")
