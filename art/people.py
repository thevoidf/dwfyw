"""Makes everyone's bodies and clothes: assets/people.bin and three textures.

    blender -b --factory-startup -P art/people.py -- [--preview DIR]

With --preview it also takes pictures of them, dressed in different ways.
"""

import math
import os
import sys
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sculpt import *  # noqa: E402,F403

# Where the middle of the head is, between the ears.
HEAD = vec(0, 1.665, 0)


def mirrored(p):
    """Everything on the left is what is on the right."""
    q = p.copy()
    q[..., 0] = np.abs(q[..., 0])
    return q


EYE = (0.0315, 0.0, -0.0705)
EYE_SIZE = 0.0122


def face(p):
    """Around the middle of the head. Chin at -0.118, crown at +0.117."""
    q = mirrored(p)
    # The skull and the big planes of the face.
    d = egg(q, (0, 0.036, 0.016), (0.0745, 0.082, 0.094))
    d = melt(d, egg(q, (0, 0.040, -0.034), (0.060, 0.050, 0.051)), 0.03)
    d = melt(d, egg(q, (0, -0.020, -0.030), (0.057, 0.062, 0.053)), 0.03)
    d = melt(d, egg(q, (0, -0.068, -0.040), (0.040, 0.040, 0.042)), 0.03)
    # The jaw, from under the ear to the chin.
    d = melt(d, rope(q, [(0.056, -0.028, 0.012), (0.051, -0.068, 0.000), (0.018, -0.101, -0.062)], (0.012, 0.012, 0.011)), 0.022)
    d = melt(d, egg(p, (0, -0.101, -0.074), (0.021, 0.013, 0.013)), 0.016)
    d = melt(d, egg(q, (0.037, -0.044, -0.046), (0.026, 0.038, 0.032)), 0.025)
    # Cheekbones and brows.
    d = melt(d, rope(q, [(0.043, -0.021, -0.066), (0.058, -0.012, -0.042), (0.066, -0.004, -0.010)], (0.010, 0.007, 0.003)), 0.030)
    d = melt(d, rope(q, [(0.008, 0.017, -0.085), (0.028, 0.023, -0.083), (0.050, 0.014, -0.064)], (0.007, 0.008, 0.007)), 0.016)
    # Hollows: temples, eyes, under the cheekbones.
    d = carve(d, egg(q, (0.080, 0.022, -0.050), (0.014, 0.026, 0.026)), 0.02)
    d = carve(d, egg(q, (0.031, -0.002, -0.094), (0.019, 0.0135, 0.016), turned(0, 0.25, -0.08)), 0.014)
    d = carve(d, egg(q, (0.072, -0.055, -0.066), (0.012, 0.022, 0.018)), 0.03)
    # Eyelids are a skin over the eyeball, with a slit.
    e = q - vec(*EYE)
    ball = np.linalg.norm(e, axis=-1)
    lid = ball - (EYE_SIZE + 0.0026)
    ex, ey = e[..., 0], e[..., 1] - 0.06 * e[..., 0]
    high = 0.0046 * (1 - np.clip(np.abs(ex + 0.001) / 0.0138, 0, 1) ** 2.2)
    low = -0.0046 * (1 - np.clip(np.abs(ex - 0.001) / 0.0138, 0, 1) ** 2.0)
    slit = np.maximum(np.maximum(ey - high, low - ey), np.abs(ex) - 0.0132)
    slit = np.maximum(slit * 0.9, e[..., 2] + 0.002)
    d = melt(d, lid, 0.0045)
    # The fold over the upper lid.
    d = carve(d, rope(q, [(0.0195, 0.0065, -0.0825), (0.031, 0.0100, -0.0850), (0.0440, 0.0055, -0.0770)], (0.0004, 0.0007, 0.0004)), 0.004)
    d = carve(d, slit, 0.0012)
    d = np.where(e[..., 2] < 0.002, np.maximum(d, -(ball - EYE_SIZE + 0.0006)), d)
    # The nose.
    d = melt(d, rope(p, [(0, 0.004, -0.080), (0, -0.034, -0.090)], (0.008, 0.0125)), 0.010)
    d = melt(d, rope(p, [(0, 0.014, -0.0835), (0, -0.006, -0.0950), (0, -0.030, -0.1085)], (0.0058, 0.0062, 0.0074)), 0.013)
    d = melt(d, egg(q, (0, -0.0325, -0.1075), (0.0088, 0.0078, 0.0088)), 0.006)
    d = melt(d, egg(q, (0.0115, -0.0365, -0.0955), (0.0062, 0.0066, 0.0098), turned(0, -0.35, 0)), 0.005)
    d = carve(d, egg(q, (0.0062, -0.0425, -0.1010), (0.0032, 0.0036, 0.0058), turned(0.3, -0.3, 0)), 0.002)
    # The muzzle, the groove under the nose, the lips.
    d = melt(d, egg(q, (0, -0.062, -0.066), (0.030, 0.026, 0.026)), 0.02)
    d = carve(d, rod(p, (0, -0.046, -0.1010), (0, -0.054, -0.0990), 0.0022), 0.006)
    d = melt(d, rope(q, [(0.0, -0.0590, -0.0910), (0.007, -0.0575, -0.0912), (0.0225, -0.0640, -0.0800)], (0.0040, 0.0043, 0.0018)), 0.005)
    d = melt(d, rope(q, [(0.0, -0.0695, -0.0885), (0.010, -0.0690, -0.0872), (0.0205, -0.0655, -0.0800)], (0.0054, 0.0050, 0.0018)), 0.005)
    d = carve(d, rope(q, [(0.0, -0.0638, -0.0962), (0.009, -0.0632, -0.0942), (0.0225, -0.0650, -0.0860)], (0.0007, 0.0006, 0.0001)), 0.0034)
    d = carve(d, egg(q, (0, -0.0800, -0.0940), (0.014, 0.0045, 0.005)), 0.010)
    # Neck.
    d = melt(d, rod(q, (0, -0.060, 0.022), (0, -0.215, 0.034), 0.050, 0.055), 0.022)
    d = melt(d, rod(q, (0.054, -0.040, 0.026), (0.014, -0.200, -0.016), 0.010, 0.010), 0.014)
    d = melt(d, egg(p, (0, -0.140, -0.026), (0.010, 0.014, 0.009)), 0.012)
    # Ears.
    lean = turned(0.18, 0.42, -0.10)
    r = (q - vec(0.0735, -0.008, 0.012)) @ lean
    ear = egg(r, (0.006, 0, 0.004), (0.0075, 0.0315, 0.0185))
    ear = carve(ear, egg(r, (0.0155, 0.004, 0.002), (0.0085, 0.0235, 0.0120)), 0.004)
    ear = melt(ear, egg(r, (0.0085, 0.000, 0.007), (0.0035, 0.0150, 0.0040)), 0.004)
    ear = carve(ear, egg(r, (0.011, -0.004, -0.004), (0.0055, 0.0070, 0.0050)), 0.003)
    ear = melt(ear, egg(r, (0.006, -0.026, -0.003), (0.0045, 0.0080, 0.0070)), 0.005)
    return melt(d, ear, 0.006)


# ---------------------------------------------------------------- hands

# Around the wrist, as a hand hangs down with the thumb ahead: the palm of the
# right hand looks at -X. The fingers are curled around a handle along Z.
def hand(p):
    d = egg(p, (0.000, -0.045, -0.002), (0.0150, 0.047, 0.040))
    d = melt(d, rod(p, (0, 0.050, 0), (0, -0.012, 0), 0.0255, 0.0225), 0.018)
    d = both(d, slab(p, (0.002, -0.02, 0), (0.044, 0.18, 0.09), soft=0.015), 0.01)
    # The ball of the thumb.
    d = melt(d, rod(p, (-0.006, -0.022, -0.020), (-0.016, -0.052, -0.034), 0.0135, 0.0125), 0.012)
    fingers = [(-0.0310, 0.0085, 1.00, 0.02), (-0.0100, 0.0089, 1.08, 0.0), (0.0110, 0.0085, 1.02, -0.02), (0.0300, 0.0074, 0.84, -0.05)]
    made = None
    for z, r, size, fan in fingers:
        at, turn = np.array((0.003, -0.084 + 0.004 * (abs(z) > 0.025), z)), 0.0
        line = [at]
        for bone, bend in ((0.043, 0.75), (0.027, 1.35), (0.021, 0.95)):
            turn += bend
            at = at + bone * size * np.array((-math.sin(turn), -math.cos(turn), fan * 0.5))
            line.append(at)
        one = rope(p, line, (r * 1.10, r * 1.03, r * 0.95, r * 0.82), 0.003)
        # Knuckles.
        one = melt(one, egg(p, line[0] + (0.002, 0, 0), (r * 0.9, r * 1.2, r * 0.9)), 0.005)
        made = one if made is None else np.minimum(melt(made, one, 0.0016), made)
    d = melt(d, made, 0.007)
    thumb = rope(p, [(-0.013, -0.040, -0.034), (-0.030, -0.068, -0.041), (-0.047, -0.088, -0.030), (-0.050, -0.098, -0.010)], (0.0120, 0.0108, 0.0098, 0.0078), 0.004)
    return melt(d, thumb, 0.009)


# ---------------------------------------------------------------- bodies

# Joints, in metres above the ground: name, parent, where. The arms are held
# out a little, so that there is room between them and the body.
SPREAD = 0.60
SHOULDER, UPPER, LOWER = vec(0.186, 1.425, 0.010), 0.285, 0.255
HIP, KNEE, ANKLE = vec(0.092, 0.930, 0.0), vec(0.092, 0.500, -0.004), vec(0.092, 0.085, 0.012)
_ALONG = vec(math.sin(SPREAD), -math.cos(SPREAD), 0)
ELBOW, WRIST = SHOULDER + _ALONG * UPPER, SHOULDER + _ALONG * (UPPER + LOWER)
LEFT = vec(-1, 1, 1)
BONES = [
    ("pelvis", -1, vec(0, 0.980, 0)),
    ("spine", 0, vec(0, 1.080, 0)),
    ("chest", 1, vec(0, 1.230, 0)),
    ("neck", 2, vec(0, 1.480, 0.020)),
    ("head", 3, vec(0, 1.560, 0.010)),
    ("arm_l", 2, SHOULDER * LEFT), ("forearm_l", 5, ELBOW * LEFT), ("hand_l", 6, WRIST * LEFT),
    ("arm_r", 2, SHOULDER), ("forearm_r", 8, ELBOW), ("hand_r", 9, WRIST),
    ("thigh_l", 0, HIP * LEFT), ("shin_l", 11, KNEE * LEFT), ("foot_l", 12, ANKLE * LEFT),
    ("thigh_r", 0, HIP), ("shin_r", 14, KNEE), ("foot_r", 15, ANKLE),
]
OUT = turned(0, 0, SPREAD)


def of_arm(q):
    """As if the right arm hung straight down from zero."""
    return (q - SHOULDER) @ OUT


def weights(p):
    """How much each bone moves each point."""
    w = np.zeros((len(p), len(BONES)))
    x, y = p[:, 0], p[:, 1]
    q = mirrored(p)
    a = of_arm(q)
    # The side of the chest is right next to the sleeve, but must stay behind
    # when the arm is raised. Wide cuffs still belong to it.
    inner = np.interp(-a[:, 1], [0.0, 0.10, 0.20, 0.30, 0.42, 0.56], [0.100, 0.072, 0.068, 0.080, 0.130, 0.200])
    arm = step(0.045, -0.075, a[:, 1]) * step(-inner - 0.018, -inner + 0.018, a[:, 0])
    arm = arm * step(0.02, 0.10, q[:, 0]) * (a[:, 1] > -0.80)
    lower = step(-UPPER + 0.045, -UPPER - 0.045, a[:, 1])
    grip = step(-UPPER - LOWER + 0.025, -UPPER - LOWER - 0.025, a[:, 1])
    right = step(-0.055, 0.055, x)
    down = 1 - arm
    leg = step(0.98, 0.80, y) * step(0.0, 0.05, q[:, 0] + 0.03)
    leg = np.where(y < 0.75, 1.0, leg)
    # Wide skirts follow the legs less than hose does.
    wide = step(0.09, 0.17, np.linalg.norm(q[:, [0, 2]] - HIP[[0, 2]], axis=1)) * step(0.36, 0.5, y)
    leg = leg * (1 - 0.35 * wide)
    shin = step(KNEE[1] + 0.055, KNEE[1] - 0.055, y)
    foot = step(ANKLE[1] + 0.035, ANKLE[1] - 0.02, y)
    head = step(1.52, 1.585, y)
    neck = step(1.45, 1.51, y)
    chest = step(1.12, 1.25, y)
    spine = step(0.98, 1.09, y)
    w[:, 4] = down * head
    w[:, 3] = down * neck * (1 - head)
    w[:, 2] = down * chest * (1 - neck)
    w[:, 1] = down * spine * (1 - chest)
    w[:, 0] = down * (1 - spine) * (1 - leg)
    for side, first, thigh in ((1 - right, 5, 11), (right, 8, 14)):
        own = (x > 0) if first == 8 else (x <= 0)
        w[:, first] = arm * own * (1 - lower)
        w[:, first + 1] = arm * own * lower * (1 - grip)
        w[:, first + 2] = arm * own * grip
        w[:, thigh] = down * (1 - spine) * leg * side * (1 - shin)
        w[:, thigh + 1] = down * (1 - spine) * leg * side * shin * (1 - foot)
        w[:, thigh + 2] = down * (1 - spine) * leg * side * foot
    return w / w.sum(1, keepdims=True)


TORSO = [(0.80, 0.010, 0.150, 0.105), (0.88, 0.012, 0.168, 0.117), (0.95, 0.014, 0.170, 0.120), (1.03, 0.008, 0.151, 0.107),
         (1.10, 0.002, 0.142, 0.101), (1.20, 0.000, 0.154, 0.110), (1.31, 0.002, 0.170, 0.119), (1.38, 0.010, 0.158, 0.108),
         (1.45, 0.018, 0.098, 0.080), (1.50, 0.022, 0.072, 0.066), (1.54, 0.022, 0.060, 0.060)]


def wider(rows, by):
    return [(y, z, rx + by, rz + by) for y, z, rx, rz in rows]


def folds(p, size, deep, seed=0, crease=0.5):
    """Cloth that hangs: soft waves with a sharper crease here and there."""
    wave = rough(p, size, 2, seed)
    sharp = 1 - np.abs(rough(p, np.asarray(size) * 1.3, 2, seed + 9)) * 2.2
    return deep * (wave - 0.45 * crease * np.clip(sharp, 0, 1) ** 2)


def shoulders(q, by):
    d = rod(q, (0.030, 1.462, 0.022), (0.160, 1.408, 0.010), 0.036 + by, 0.050 + by)
    return melt(d, rod(q, (0.172, 1.402, 0.008), (0.205, 1.350, 0.008), 0.050 + by, 0.048 + by), 0.03)


def sleeve(q, by, end=0.545, cuff=0.034, bell=0.0, seed=0, deep=0.0075):
    """A sleeve around an arm, bunching at the elbow and the wrist."""
    a = of_arm(q)
    along = -a[..., 1]
    r = np.interp(along, [0, 0.12, UPPER, 0.40, end], [0.050 + by, 0.047 + by, 0.040 + by, 0.038 + by, cuff + 0.004])
    r = r + bell * step(0.26, end, along)
    d = np.sqrt(a[..., 0] ** 2 + (a[..., 2] - bell * 0.35 * step(0.26, end, along)) ** 2 + np.maximum(0.03 - along, 0) ** 2) - r
    bunch = 0.45 + 0.55 * np.exp(-(((along - UPPER) / 0.09) ** 2)) + 0.6 * step(end - 0.12, end, along)
    d = d - folds(a + vec(0, 0.45, 0) * a[..., 2:3], (0.055, 0.030, 0.055), deep, 20 + seed) * bunch
    return both(d, along - end, 0.008) * 0.85


def skirt(p, top, hem, low, waist=1.04, seed=0, deep=0.022, wide=0.028):
    """Cloth hanging from a belt. `top` and `low` are half width and half depth."""
    y = p[..., 1]
    t = np.clip((waist - y) / (waist - hem), 0, 1.05)
    ease = t**0.75
    rx, rz = top[0] + (low[0] - top[0]) * ease, top[1] + (low[1] - top[1]) * ease
    # Folds run straight out, or they would come loose from the rest.
    round_ = np.stack([p[..., 0] / low[0], p[..., 2] / low[1]], -1)
    round_ = round_ / np.maximum(np.linalg.norm(round_, axis=-1, keepdims=True), 1e-6) * (low[0] + low[1]) * 0.4
    q = np.stack([round_[..., 0], y * 0.12, round_[..., 1]], -1)
    d = (np.sqrt((p[..., 0] / rx) ** 2 + ((p[..., 2] - 0.008) / rz) ** 2) - 1) * np.minimum(rx, rz) * 0.9
    # Pleats grow deeper on the way down.
    d = d - folds(q, (0.075, 0.075, 0.075), deep, 40 + seed, 0.35) * step(0.0, 0.55, t) - 0.35 * folds(p, (0.10, 0.22, 0.10), deep, 50 + seed)
    edge = hem + 0.012 * noise(p, (0.09, 1, 0.09), seed)
    return both(d * 0.8, np.maximum(edge - y, y - waist - 0.05), 0.010)


def upper(p, by, seed=0, deep=0.008, loose=0.012):
    """What is worn above the belt, falling over it a bit."""
    q = mirrored(p)
    d = trunk(p, wider(TORSO, by), 2.2)
    blouse = loose * np.exp(-(((p[..., 1] - 1.13) / 0.055) ** 2))
    d = melt(d - blouse, shoulders(q, by), 0.045)
    pull = p + np.stack([np.zeros_like(p[..., 0]), 0.5 * np.abs(p[..., 0]), 0 * p[..., 0]], -1)
    quiet = 1 - 0.8 * np.exp(-(((p[..., 1] - 1.04) / 0.035) ** 2))
    d = d - folds(pull, (0.11, 0.060, 0.11), deep, seed) * quiet
    # The neckline.
    return both(d, p[..., 1] - 1.505 - 0.25 * (p[..., 2] - 0.02), 0.012)


CINCH = (0.166, 0.121)


def tunic(p):
    q = mirrored(p)
    d = melt(upper(p, 0.013), sleeve(q, 0.012), 0.028)
    return melt(d, skirt(p, CINCH, 0.63, (0.232, 0.200)), 0.012)


def gown(p):
    """What women wear, down to the ground."""
    q = mirrored(p)
    d = upper(p, 0.010, 3, 0.006, 0.006)
    d = melt(d, egg(q, (0.066, 1.300, -0.088), (0.060, 0.062, 0.052)), 0.045)
    d = melt(d, sleeve(q, 0.007, seed=3), 0.028)
    return melt(d, skirt(p, (0.162, 0.118), 0.055, (0.315, 0.290), seed=3, deep=0.030), 0.014)


def robe(p):
    q = mirrored(p)
    d = melt(upper(p, 0.022, 5, 0.012, 0.022), sleeve(q, 0.018, 0.53, 0.05, 0.050, 5, 0.012), 0.035)
    return melt(d, skirt(p, (0.176, 0.131), 0.045, (0.275, 0.250), seed=5, deep=0.030), 0.016)


def mantle(p):
    """A short cape over the shoulders."""
    d = robe(p) - 0.013
    y = p[..., 1]
    edge = 1.235 + 0.012 * noise(p, (0.06, 1, 0.06), 61)
    cape = trunk(p, [(1.18, 0.008, 0.285, 0.195), (1.30, 0.008, 0.262, 0.178), (1.40, 0.012, 0.212, 0.140), (1.46, 0.018, 0.130, 0.098), (1.535, 0.022, 0.080, 0.082)])
    cape = cape - folds(np.stack([p[..., 0], y * 0.2, p[..., 2]], -1), (0.07, 0.07, 0.07), 0.014, 62) * step(1.45, 1.28, y)
    return both(melt(cape, both(d, 1.30 - y, 0.01), 0.02), edge - y, 0.008)


def noble(p):
    q = mirrored(p)
    d = melt(upper(p, 0.017, 7, 0.008, 0.014), sleeve(q, 0.013, 0.535, 0.040, 0.014, 7), 0.03)
    return melt(d, skirt(p, (0.170, 0.125), 0.30, (0.262, 0.235), seed=7, deep=0.026), 0.014)


def collar(p):
    """Fur around a noble neck."""
    y = p[..., 1]
    d = noble(p) - 0.020 - 0.010 * rough(p, (0.022, 0.05, 0.022), 2, 70)
    reach = 1.375 - 0.30 * step(0.09, 0.0, np.abs(p[..., 0])) * step(0.0, -0.05, p[..., 2])
    return both(both(d, reach - y, 0.02), of_arm(mirrored(p))[..., 1] * -1 - 0.075, 0.02)


def band(of, low, high, thick):
    return lambda p: both(of(p) - thick, np.maximum(low - p[..., 1], p[..., 1] - high), 0.004)


def chain(p):
    """A chain of office."""
    d = None
    for i in range(-7, 8):
        t = i / 7
        at = vec(t * 0.125, 1.255 + 0.165 * t * t, -0.16)
        z = np.linspace(-0.22, -0.02, 80)
        line = np.stack([np.full(80, at[0]), np.full(80, at[1]), z], -1).astype(np.float32)
        at[2] = z[np.argmin(np.abs(noble(line)))] - 0.004
        if abs(t) > 0.8:
            at[2] -= 0.012
        one = egg(p, at, (0.011, 0.008 if i % 2 else 0.011, 0.005))
        d = one if d is None else np.minimum(d, one)
        if i == 0:
            d = np.minimum(d, egg(p, at - vec(0, 0.030, 0.002), (0.021, 0.024, 0.006)))
    return d


def mail(p):
    q = mirrored(p)
    d = melt(upper(p, 0.019, 9, 0.006, 0.016), sleeve(q, 0.018, 0.335, 0.064, 0, 9, 0.004), 0.03)
    return melt(d, skirt(p, (0.171, 0.126), 0.56, (0.232, 0.205), seed=9, deep=0.014), 0.014)


def undersleeves(p):
    a = of_arm(mirrored(p))
    return both(sleeve(mirrored(p), 0.008, seed=11), a[..., 1] + 0.27, 0.006)


def jerkin(p):
    """Padded leather without sleeves, over a tunic."""
    y = p[..., 1]
    a = of_arm(mirrored(p))
    d = tunic(p) - 0.013
    arms = np.minimum(np.minimum(-a[..., 1] - 0.045, mirrored(p)[..., 0] - 0.19), y - 1.12)
    arms = np.maximum(arms, mirrored(p)[..., 0] - 0.27)
    d = both(d, np.maximum(arms, 0.80 - y), 0.010)
    # Open a little at the throat.
    return carve(d, egg(p, (0, 1.50, -0.12), (0.030, 0.09, 0.07)), 0.01)


def apron(p):
    y = p[..., 1]
    wide = np.where(y > 1.06, 0.115 + 0.0 * y, 0.115 + 0.075 * step(1.06, 0.95, y))
    panel = np.maximum(np.maximum(0.50 - y, y - 1.36), np.maximum(np.abs(p[..., 0]) - wide, p[..., 2] + 0.02))
    # It fits over a gown as well.
    under = np.minimum(tunic(p), gown(p))
    front = both(under - 0.010, panel, 0.006)
    strap = both(under - 0.009, np.maximum(np.abs(np.abs(p[..., 0]) - 0.062) - 0.013, 1.32 - y), 0.004)
    return np.minimum(front, strap)


def belt(p):
    d = trunk(p, [(0.98, 0.008, 0.196, 0.152), (1.04, 0.008, 0.190, 0.146), (1.10, 0.004, 0.194, 0.150)])
    d = both(d, np.abs(p[..., 1] - 1.040 - 0.02 * p[..., 0]) - 0.019, 0.004)
    # The end hangs down, and there is a pouch.
    d = np.minimum(d, slab(p, (0.045, 0.955, -0.160), (0.026, 0.17, 0.007), turned(0.16, 0, 0.05), 0.003))
    pouch = melt(egg(p, (-0.162, 0.962, -0.085), (0.040, 0.052, 0.030), turned(0, 0.9, 0)), egg(p, (-0.162, 0.998, -0.085), (0.036, 0.024, 0.030), turned(0, 0.9, 0)), 0.004)
    return np.minimum(d, pouch)


def buckle(p):
    d = slab(p, (0, 1.040, -0.143), (0.048, 0.050, 0.012), None, 0.004)
    return np.minimum(carve(d, slab(p, (0, 1.040, -0.143), (0.030, 0.032, 0.05), None, 0.003), 0.002), slab(p, (0.004, 1.040, -0.146), (0.036, 0.006, 0.008), None, 0.002))


def bracers(p):
    a = of_arm(mirrored(p))
    along = -a[..., 1]
    r = np.interp(along, [0.36, 0.42, 0.53], [0.060, 0.058, 0.047])
    d = np.linalg.norm(a[..., [0, 2]], axis=-1) - r
    return both(d, np.maximum(0.365 - along, along - 0.525), 0.006)


def hose(p):
    q = mirrored(p)
    d = rod(q, (0.088, 0.83, 0.006), (0.092, 0.52, -0.002), 0.086, 0.060)
    d = melt(d, rod(q, (0.092, 0.50, -0.004), (0.092, 0.24, 0.012), 0.056, 0.050), 0.02)
    d = melt(d, egg(q, (0.092, 0.355, 0.026), (0.048, 0.10, 0.046)), 0.03)
    return d - folds(p, (0.06, 0.035, 0.06), 0.006, 15) * (0.5 + np.exp(-(((p[..., 1] - 0.48) / 0.08) ** 2)))


def boots(p):
    q = mirrored(p)
    d = rod(q, (0.092, 0.33, 0.016), (0.092, 0.12, 0.014), 0.064, 0.048)
    d = melt(d, egg(q, (0.092, 0.31, 0.028), (0.060, 0.09, 0.060)), 0.02)
    foot = rod(q, (0.092, 0.058, 0.030), (0.098, 0.040, -0.115), 0.042, 0.036)
    foot = melt(foot, egg(q, (0.096, 0.036, -0.140), (0.041, 0.030, 0.058)), 0.02)
    d = melt(d, foot, 0.045)
    d = d - folds(p, (0.07, 0.022, 0.07), 0.007, 16) * step(0.30, 0.10, p[..., 1]) * step(0.05, 0.10, p[..., 1])
    # A turned-down top, and a flat sole.
    top = both(rod(q, (0.092, 0.345, 0.016), (0.092, 0.295, 0.018), 0.071, 0.074), np.maximum(0.300 - p[..., 1], p[..., 1] - 0.348), 0.006)
    d = melt(both(d, p[..., 1] - 0.34, 0.008), top, 0.006)
    sole = both(foot - 0.005, p[..., 1] - 0.016, 0.003)
    return both(np.minimum(d, sole), -p[..., 1], 0.003)


def feet(p):
    q = mirrored(p)
    d = rod(q, (0.092, 0.44, 0.006), (0.092, 0.10, 0.018), 0.050, 0.033)
    d = melt(d, egg(q, (0.092, 0.345, 0.030), (0.044, 0.10, 0.044)), 0.03)
    foot = melt(egg(q, (0.092, 0.036, 0.040), (0.029, 0.034, 0.032)), rod(q, (0.091, 0.070, 0.005), (0.096, 0.026, -0.095), 0.034, 0.024), 0.03)
    foot = melt(foot, egg(q, (0.098, 0.022, -0.095), (0.040, 0.020, 0.036)), 0.02)
    d = melt(d, foot, 0.03)
    d = melt(d, egg(q, (0.122, 0.085, 0.018), (0.012, 0.012, 0.012)), 0.012)
    d = melt(d, egg(q, (0.064, 0.092, 0.012), (0.012, 0.012, 0.012)), 0.012)
    toes = None
    for i, (x, z, r) in enumerate([(0.070, -0.146, 0.0125), (0.090, -0.150, 0.0095), (0.106, -0.142, 0.0088), (0.120, -0.130, 0.0082), (0.132, -0.115, 0.0078)]):
        toe = rod(q, (x, 0.018, z + 0.045), (x, 0.011, z), r, r)
        toes = toe if toes is None else np.minimum(toes, toe)
    return both(melt(d, toes, 0.006), -p[..., 1], 0.002)


# ---------------------------------------------------------------- heads


def head(p):
    return face(p - HEAD)


def scalp(q, low=0.0):
    """Between 0 and 1: how much hair grows there. `q` is around the head."""
    # The hairline goes over the forehead, past the temples and behind the ears.
    front = 0.058 + 0.02 * low - 0.35 * np.clip(np.abs(q[..., 0]) - 0.040, 0, 1)
    line = np.where(q[..., 2] < -0.030, front, np.interp(q[..., 2], [-0.030, 0.004, 0.022, 0.05, 0.12], [0.030, -0.006, 0.014, -0.055, -0.075]))
    line = line + 0.010 * noise(q, (0.012, 0.2, 0.05), 79)
    return step(line - 0.012, line + 0.045, q[..., 1]) ** 0.7


def strands(q, turn=1.0, deep=0.004, seed=80):
    """Locks of hair, running down and back from the crown."""
    round_ = np.arctan2(q[..., 0], q[..., 2] + 0.02)
    down = np.arccos(np.clip((q[..., 1] - 0.02) / np.maximum(np.linalg.norm(q - vec(0, 0.02, 0), axis=-1), 1e-6), -1, 1))
    f = np.stack([round_ * 5.0 + 0.9 * turn * down, down * 0.55, np.linalg.norm(q, axis=-1) * 3], -1)
    return deep * (noise(f, 0.42, seed) + 0.55 * noise(f, 0.17, seed + 1))


def hair_short(p):
    q = p - HEAD
    m = scalp(q)
    d = face(q) - (0.016 * m - 0.003) - 0.004 * step(0.02, 0.10, q[..., 1]) * m
    return np.maximum(d - strands(q) * m, (0.18 - m) * 0.02)


def hair_long(p):
    q = p - HEAD
    m = scalp(q)
    d = np.maximum(face(q) - (0.018 * m - 0.003) - 0.004 * step(0.02, 0.10, q[..., 1]) * m, (0.18 - m) * 0.02)
    s = mirrored(q)
    fall = rope(s, [(0.060, 0.030, 0.020), (0.076, -0.050, 0.028), (0.070, -0.135, 0.040), (0.060, -0.190, 0.048)], (0.030, 0.028, 0.026, 0.012), 0.02)
    fall = melt(fall, rope(s, [(0.02, 0.03, 0.070), (0.022, -0.080, 0.078), (0.025, -0.205, 0.078)], (0.040, 0.040, 0.018), 0.02), 0.025)
    fall = np.maximum(fall, -(face(q) + 0.004))
    return melt(d, fall, 0.012) - strands(q, 0.4, 0.0050) * np.maximum(m, step(0.0, -0.03, q[..., 1]))


def hair_woman(p):
    """Parted in the middle and gathered in a braid."""
    q = p - HEAD
    m = scalp(q, 0.6)
    part = 0.004 * np.exp(-((q[..., 0] / 0.006) ** 2)) * step(0.05, 0.02, q[..., 2])
    d = np.maximum(face(q) - (0.015 * m - 0.003) + part * m, (0.18 - m) * 0.02)
    s = mirrored(q)
    d = melt(d, rope(s, [(0.052, 0.050, -0.052), (0.078, 0.004, -0.018), (0.070, -0.035, 0.040), (0.02, -0.055, 0.090)], (0.015, 0.017, 0.016, 0.018), 0.01), 0.030)
    braid = None
    for i in range(9):
        t = i / 8
        at = (0.011 * (-1) ** i, -0.055 - 0.30 * t, 0.098 + 0.045 * math.sin(t * 2.6))
        one = egg(q, at, (0.021 - 0.009 * t, 0.028, 0.017 - 0.006 * t), turned(0, 0, 0.6 * (-1) ** i))
        braid = one if braid is None else melt(braid, one, 0.003)
    return melt(d, braid, 0.008) - strands(q, 1.6, 0.0032) * np.maximum(m, 0.7)


def growth(q, long):
    """Where a beard grows."""
    jaw = step(-0.046, -0.070, q[..., 1] + 0.35 * np.clip(np.abs(q[..., 0]) - 0.03, 0, 1) - 0.62 * np.clip(q[..., 2] + 0.055, 0, 0.08))
    mouth = np.sqrt((q[..., 0] / 0.027) ** 2 + ((q[..., 1] + 0.0645) / 0.0125) ** 2)
    lip = step(0.9, 1.35, mouth)
    under = step(-0.150, -0.110, q[..., 1])
    front = step(0.020, 0.002, q[..., 2])
    return jaw * lip * under * front


def moustache(q):
    s = mirrored(q)
    return rope(s, [(0.002, -0.0515, -0.0985), (0.014, -0.0545, -0.0945), (0.028, -0.0660, -0.0830), (0.034, -0.0800, -0.0740)], (0.0050, 0.0062, 0.0060, 0.0050), 0.005)


def beard_short(p):
    q = p - HEAD
    m = growth(q, False)
    d = np.maximum(face(q) - (0.0095 * m - 0.003), (0.30 - m) * 0.02)
    return melt(d, moustache(q), 0.004) - strands(q, 0.0, 0.0022, 90)


def beard_long(p):
    q = p - HEAD
    m = growth(q, True)
    d = np.maximum(face(q) - (0.014 * m - 0.003), (0.30 - m) * 0.02)
    tip = rope(q, [(0, -0.098, -0.070), (0.004, -0.150, -0.078), (0.0, -0.205, -0.066)], (0.033, 0.030, 0.010), 0.02)
    return melt(melt(d, tip, 0.022), moustache(q), 0.005) - strands(q, 0.0, 0.0040, 92)


def brows(p):
    s = mirrored(p - HEAD)
    line = rope(s, [(0.0125, 0.0170, -0.0890), (0.030, 0.0245, -0.0870), (0.0475, 0.0180, -0.0725)], (0.0026, 0.0030, 0.0012), 0.003)
    return line


def hood(p):
    q = p - HEAD
    d = egg(q, (0, 0.034, 0.020), (0.093, 0.102, 0.112))
    d = melt(d, rod(q, (0, 0.02, 0.012), (0, -0.13, 0.022), 0.088, 0.080), 0.04)
    d = melt(d, rod(q, (0, 0.06, 0.09), (0, 0.01, 0.150), 0.042, 0.014), 0.05)
    cape = trunk(p, [(1.29, 0.008, 0.282, 0.190), (1.36, 0.010, 0.262, 0.176), (1.42, 0.014, 0.212, 0.146), (1.47, 0.020, 0.145, 0.116), (1.53, 0.024, 0.092, 0.092), (1.58, 0.02, 0.080, 0.085)])
    d = melt(d, cape, 0.03)
    d = d - folds(p, (0.07, 0.045, 0.07), 0.009, 64)
    d = both(d, 1.325 + 0.012 * noise(p, (0.06, 1, 0.06), 65) - p[..., 1], 0.008)
    # The opening for the face.
    hole = egg(q, (0, -0.018, -0.105), (0.062, 0.096, 0.088))
    d = carve(d, hole, 0.008)
    return np.maximum(d, -(face(q) + 0.001))


def helm(p):
    """A pointed helmet with a bar over the nose."""
    q = p - HEAD
    r = np.interp(q[..., 1], [0.020, 0.045, 0.080, 0.110, 0.140, 0.165], [0.094, 0.094, 0.082, 0.060, 0.032, 0.004])
    deep = np.sqrt((q[..., 0] / 0.94) ** 2 + ((q[..., 2] - 0.010) / 1.13) ** 2)
    d = both((deep - r) * 0.72, np.maximum(0.022 - q[..., 1], q[..., 1] - 0.168), 0.003)
    # A riveted band, and ribs over the top.
    rim = both((deep - r - 0.0035) * 0.9, np.abs(q[..., 1] - 0.034) - 0.012, 0.002)
    ribs = both((deep - r - 0.0030) * 0.8, np.minimum(np.abs(q[..., 0]), np.abs(q[..., 2] - 0.01)) - 0.009, 0.002)
    d = np.minimum(d, np.minimum(rim, both(ribs, np.maximum(0.022 - q[..., 1], q[..., 1] - 0.16), 0.002)))
    nose = slab(q, (0, 0.000, -0.1130), (0.020, 0.082, 0.0055), turned(0.10, 0, 0), 0.002)
    return np.minimum(d, nose)


def coif(p):
    """Mail over the head and neck, under a helmet."""
    q = p - HEAD
    d = egg(q, (0, 0.020, 0.012), (0.091, 0.100, 0.106))
    d = melt(d, rod(q, (0, -0.03, 0.012), (0, -0.13, 0.022), 0.082, 0.078), 0.04)
    cape = trunk(p, [(1.32, 0.008, 0.240, 0.178), (1.40, 0.012, 0.212, 0.156), (1.46, 0.020, 0.140, 0.112), (1.53, 0.024, 0.086, 0.088), (1.58, 0.02, 0.078, 0.082)])
    d = melt(d, cape, 0.03) - folds(p, (0.07, 0.045, 0.07), 0.004, 66)
    d = carve(d, egg(q, (0, -0.012, -0.105), (0.058, 0.084, 0.088)), 0.008)
    return both(np.maximum(d, -(face(q) + 0.001)), np.maximum(1.335 - p[..., 1], q[..., 1] - 0.030), 0.004)


def kerchief(p):
    """Tied around the head, with a knot behind. Sailors wear it."""
    q = p - HEAD
    d = egg(q, (0, 0.032, 0.016), (0.0865, 0.093, 0.1055))
    d = d - folds(p, (0.05, 0.020, 0.05), 0.0045, 67)
    # Down over the forehead, above the ears and into the neck.
    edge = np.interp(q[..., 2], [-0.10, -0.03, 0.03, 0.10], [0.044, 0.036, 0.018, -0.030])
    d = both(d, edge - q[..., 1], 0.005)
    knot = egg(q, (0, -0.012, 0.112), (0.021, 0.016, 0.014))
    for sx, long in ((-1, 0.10), (1, 0.13)):
        end = rope(q, [(0, -0.012, 0.114), (sx * 0.022, -0.055, 0.126), (sx * 0.030, -0.02 - long, 0.112)], (0.010, 0.016, 0.019), 0.01)
        knot = melt(knot, end - folds(p, 0.02, 0.003, 68), 0.004)
    return melt(d, knot, 0.006)


# ---------------------------------------------------------------- bones


def skull(p):
    """What is left of a head."""
    q = p - HEAD
    s = mirrored(q)
    d = egg(s, (0, 0.036, 0.018), (0.071, 0.077, 0.090))
    d = melt(d, egg(s, (0, 0.018, -0.045), (0.050, 0.044, 0.040)), 0.03)
    # Brow, cheekbones and the upper jaw.
    d = melt(d, rope(s, [(0.006, 0.014, -0.082), (0.030, 0.021, -0.080), (0.052, 0.008, -0.058)], (0.007, 0.0075, 0.006)), 0.010)
    d = melt(d, rope(s, [(0.030, -0.030, -0.074), (0.054, -0.022, -0.054), (0.066, -0.012, -0.010), (0.066, -0.004, 0.014)], (0.010, 0.0085, 0.0048, 0.0050)), 0.008)
    d = melt(d, egg(s, (0, -0.040, -0.058), (0.029, 0.024, 0.030)), 0.014)
    d = melt(d, rope(s, [(0, 0.012, -0.082), (0, -0.010, -0.092)], (0.0065, 0.0045)), 0.006)
    # Holes: eyes, nose, and behind the cheekbones.
    d = carve(d, egg(s, (0.030, -0.004, -0.078), (0.0185, 0.0165, 0.030), turned(0, 0.25, -0.12)), 0.004)
    d = carve(d, egg(s, (0.0055, -0.027, -0.088), (0.0075, 0.0135, 0.020), turned(0, 0, -0.30)), 0.002)
    d = carve(d, egg(s, (0.064, -0.020, -0.030), (0.011, 0.030, 0.026)), 0.006)
    d = carve(d, egg(s, (0, -0.075, 0.000), (0.040, 0.030, 0.042)), 0.010)
    # The lower jaw hangs a little open.
    jaw = rope(s, [(0.056, -0.012, 0.004), (0.050, -0.074, -0.004), (0.026, -0.099, -0.052), (0.0, -0.103, -0.074)], (0.0070, 0.0095, 0.0095, 0.0110), 0.006)
    d = np.minimum(d, jaw)
    for row, y in ((0, -0.0655), (1, -0.0860)):
        for i in range(5):
            a = (i + 0.5) * 0.27
            at = (0.0275 * math.sin(a) * 1.05, y, -0.052 - 0.0335 * math.cos(a))
            d = np.minimum(d, slab(s, at, (0.0080, 0.0165, 0.0065), turned(0, -a, 0), 0.0022))
    return d


def bones(p):
    """Everything below the skull."""
    q = mirrored(p)
    d = None

    def add(shape, k=0.0):
        nonlocal d
        d = shape if d is None else (melt(d, shape, k) if k else np.minimum(d, shape))

    # The spine, one bone after the other.
    line = [(1.585, 0.020), (1.50, 0.026), (1.40, 0.052), (1.28, 0.060), (1.16, 0.044), (1.05, 0.034), (0.965, 0.046)]
    for i in range(22):
        y = 1.585 - i * 0.0295
        z = float(np.interp(y, [a for a, _ in line[::-1]], [b for _, b in line[::-1]]))
        r = 0.0135 + 0.011 * i / 21
        add(egg(q, (0, y, z), (r * 1.15, 0.0155, r)))
        add(rod(q, (0, y, z), (0, y - 0.012, z + r + 0.024), 0.0062, 0.0040), 0.004)
        add(rod(q, (0, y, z + 0.008), (r + 0.017, y, z + 0.018), 0.0052, 0.0036), 0.004)
    # Ribs, on their way round to the breastbone.
    add(rope(q, [(0, 1.415, -0.066), (0, 1.33, -0.094), (0, 1.235, -0.102)], (0.0150, 0.0135, 0.0080)))
    for i in range(10):
        y = 1.445 - i * 0.0315
        wide = (0.070, 0.098, 0.116, 0.128, 0.136, 0.141, 0.143, 0.140, 0.132, 0.118)[i]
        back = float(np.interp(y, [1.13, 1.28, 1.40, 1.50], [0.044, 0.062, 0.055, 0.034]))
        drop = 0.030 + 0.006 * i
        front = max(1.245, y - drop + 0.012)
        points = [(0.014, y + 0.004, back), (wide * 0.62, y - 0.004, back + 0.026), (wide, y - drop * 0.55, 0.012), (wide * 0.80, y - drop, -0.058)]
        if i < 8:
            points.append((0.014, front, -0.092 + 0.018 * (i == 0)))
        add(rope(q, points, [0.0062] * len(points), 0.006))
    # Collarbones and shoulder blades.
    add(rope(q, [(0.012, 1.428, -0.062), (0.090, 1.450, -0.042), (0.172, 1.444, 0.004)], (0.0085, 0.0070, 0.0090), 0.006))
    add(egg(q, (0.108, 1.372, 0.082), (0.044, 0.072, 0.0085), turned(0.16, 0.42, 0.18)))
    add(rod(q, (0.075, 1.405, 0.092), (0.176, 1.440, 0.030), 0.0070, 0.0095), 0.006)
    # Hips.
    hip = egg(q, (0.086, 0.985, 0.020), (0.064, 0.072, 0.016), turned(0.15, 0.75, 0.15))
    hip = melt(hip, rope(q, [(0.092, 0.930, 0.004), (0.050, 0.890, -0.046), (0.0, 0.900, -0.060)], (0.026, 0.0125, 0.0125)), 0.014)
    hip = melt(hip, rope(q, [(0.092, 0.930, 0.010), (0.062, 0.862, 0.024), (0.045, 0.892, -0.040)], (0.024, 0.0150, 0.0110)), 0.012)
    add(hip)
    add(egg(q, (0, 0.955, 0.056), (0.046, 0.056, 0.018), turned(-0.3, 0, 0)), 0.008)
    # Arms, as if they hung straight down.
    a = of_arm(q)
    add(melt(rod(a, (0, 0.002, 0), (0, -UPPER + 0.012, 0), 0.0125, 0.0115), egg(a, (-0.006, 0.0, 0), (0.0235, 0.0235, 0.0235)), 0.016))
    add(rod(a, (-0.018, -UPPER + 0.010, 0), (0.018, -UPPER + 0.010, 0), 0.0155, 0.0145), 0.010)
    add(rope(a, [(-0.008, -UPPER - 0.004, 0.010), (-0.010, -0.42, 0.008), (0.002, -0.530, 0.014)], (0.0135, 0.0078, 0.0090)))
    add(rope(a, [(0.012, -UPPER - 0.016, -0.004), (0.014, -0.42, -0.014), (0.002, -0.532, -0.012)], (0.0110, 0.0080, 0.0125)))
    # Hands, around a handle.
    h = a + vec(0, UPPER + LOWER, 0)
    add(egg(h, (0, -0.014, 0), (0.0125, 0.0160, 0.0250)))
    for z, size, fan in ((-0.0290, 1.00, 0.02), (-0.0095, 1.08, 0.0), (0.0100, 1.02, -0.02), (0.0280, 0.84, -0.05)):
        at, turn = np.array((0.003, -0.084, z)), 0.0
        add(rod(h, (0, -0.020, z * 0.6), at, 0.0052, 0.0064))
        for bone, bend in ((0.043, 0.75), (0.027, 1.35), (0.021, 0.95)):
            turn += bend
            to = at + bone * size * np.array((-math.sin(turn), -math.cos(turn), fan * 0.5))
            add(rod(h, at, to, 0.0060, 0.0050))
            at = to
    add(rope(h, [(-0.008, -0.022, -0.020), (-0.030, -0.068, -0.041), (-0.047, -0.088, -0.030), (-0.050, -0.098, -0.010)], (0.0060, 0.0062, 0.0056, 0.0045), 0.003))
    # Legs.
    add(melt(rod(q, (0.112, 0.900, 0.004), (0.094, 0.525, -0.002), 0.0150, 0.0150), egg(q, (0.092, 0.930, 0.004), (0.0230, 0.0230, 0.0230)), 0.024))
    add(rod(q, (0.072, 0.520, 0.004), (0.114, 0.520, 0.004), 0.0220, 0.0220), 0.016)
    add(egg(q, (0.092, 0.518, -0.030), (0.0190, 0.0215, 0.0110)))
    add(rod(q, (0.072, 0.478, 0.002), (0.110, 0.478, 0.002), 0.0190, 0.0190))
    add(rope(q, [(0.088, 0.475, -0.002), (0.088, 0.30, -0.004), (0.084, 0.100, 0.010)], (0.0190, 0.0115, 0.0165)), 0.012)
    add(rope(q, [(0.124, 0.465, 0.016), (0.124, 0.28, 0.016), (0.112, 0.082, 0.014)], (0.0085, 0.0062, 0.0105)))
    add(egg(q, (0.094, 0.062, 0.004), (0.022, 0.024, 0.032)))
    add(rod(q, (0.092, 0.050, 0.020), (0.090, 0.030, 0.056), 0.0190, 0.0190), 0.012)
    for i in range(5):
        x, long = 0.066 + i * 0.0165, (0.150, 0.152, 0.144, 0.132, 0.116)[i]
        r = 0.0095 if i == 0 else 0.0068
        add(rope(q, [(0.086 + i * 0.004, 0.050, -0.016), (x, 0.026, -0.082), (x + 0.002, 0.012, -long)], (r, r * 0.9, r * 0.8), 0.004))
    return both(d, -p[..., 1], 0.002)


def bone_color(p):
    c = 0.70 * (1 + 0.20 * rough(p, 0.05, 4, 140)) * (1 + 0.10 * noise(p, 0.005, 141))
    # Earth has got into them.
    dirt = step(0.05, 0.75, rough(p, (0.03, 0.05, 0.03), 4, 142))
    return c[..., None] * vec(1, 0.93, 0.78) * (1 - dirt[..., None] * vec(0.42, 0.50, 0.58))


def bone_bump(p):
    return 0.0006 * rough(p, 0.012, 3, 143) - 0.0011 * step(0.45, 0.8, rough(p, (0.006, 0.03, 0.006), 2, 144))


# ---------------------------------------------------------------- surfaces


def skin_color(p):
    q = mirrored(p - HEAD)
    c = np.full(p.shape, 0.80, np.float32) * (1 + 0.07 * rough(p, 0.02, 3, 100))[..., None] * (1 + 0.05 * noise(p, 0.0035, 101))[..., None]
    red = lambda at, size: np.exp(-((np.linalg.norm(q - vec(*at), axis=-1) / size) ** 2))
    warm = 0.8 * red((0.046, -0.028, -0.068), 0.026) + 0.9 * red((0, -0.034, -0.108), 0.017) + 0.9 * red((0.082, 0.0, 0.015), 0.030) + 0.3 * red((0, -0.105, -0.08), 0.02)
    c = c * (1 - np.clip(warm, 0, 1)[..., None] * vec(0.02, 0.20, 0.20))
    around = np.exp(-((np.linalg.norm((q - vec(*EYE)) * vec(0.8, 1.2, 0.5), axis=-1) / 0.017) ** 2))
    c = c * (1 - around[..., None] * vec(0.16, 0.24, 0.20))
    lips = np.maximum(np.exp(-((rope(q, [(0, -0.0590, -0.0920), (0.009, -0.0585, -0.0905), (0.0215, -0.0640, -0.0810)], (0.002, 0.002, 0.0005)) / 0.0036).clip(0) ** 2)),
                      np.exp(-((rope(q, [(0, -0.0690, -0.0890), (0.010, -0.0688, -0.0872), (0.0200, -0.0655, -0.0810)], (0.002, 0.002, 0.0005)) / 0.0040).clip(0) ** 2)))
    c = c * (1 - lips[..., None] * vec(0.14, 0.42, 0.40))
    # Lashes darken the edge of the lids.
    e = q - vec(*EYE)
    lash = np.exp(-(((np.linalg.norm(e, axis=-1) - EYE_SIZE) / 0.0016) ** 2)) * step(-0.002, -0.006, e[..., 2]) * (e[..., 1] > -0.001)
    return c * (1 - 0.6 * lash[..., None])


def eye_color(p):
    e = mirrored(p - HEAD) - vec(*EYE)
    # Looking straight ahead.
    r = np.where(e[..., 2] < 0, np.linalg.norm(e[..., :2] - vec(0, 0.0003), axis=-1), 1)
    c = np.full(p.shape, 0.78, np.float32) * vec(1, 0.96, 0.92)
    c = c * (1 - 0.35 * step(0.006, 0.012, np.abs(e[..., 0]))[..., None] * vec(0.3, 1, 1))
    iris = step(0.0062, 0.0056, r)[..., None]
    ray = 0.75 + 0.5 * noise(np.stack([np.arctan2(e[..., 1], e[..., 0]) * 5, r * 100, 0 * r], -1), 0.5, 4)
    tone = (ray * step(0.0066, 0.0045, r))[..., None] * vec(0.13, 0.085, 0.045) + 0.012
    c = c * (1 - iris) + tone * iris
    c = c * (1 - 0.97 * step(0.0027, 0.0022, r)[..., None])
    glint = np.linalg.norm(e[..., :2] - vec(0.0018, 0.0024), axis=-1)
    c = np.maximum(c, 0.9 * step(0.0011, 0.0006, np.where(e[..., 2] < 0, glint, 1))[..., None])
    # In the shade of the upper lid.
    return c * (1 - 0.45 * step(0.0005, 0.0060, e[..., 1])[..., None])


def cloth_color(p, seed=0, hem=None):
    c = 0.74 * (1 + 0.16 * rough(p, 0.10, 4, 110 + seed) + 0.09 * noise(p, (0.006, 0.0035, 0.006), 111))
    if hem is not None:
        mud = step(hem + 0.22, hem - 0.02, p[..., 1] + 0.05 * rough(p, 0.05, 2, 112))
        return c[..., None] * (1 - mud[..., None] * vec(0.42, 0.50, 0.58))
    return np.repeat(c[..., None], 3, -1)


def weave(p):
    return 0.00035 * noise(p, (0.0045, 0.0030, 0.0045), 113) + 0.0007 * rough(p, 0.02, 2, 114)


def hide_color(p):
    c = 0.70 * (1 + 0.30 * rough(p, 0.06, 4, 120)) * (1 + 0.12 * noise(p, 0.004, 121))
    scuff = step(0.35, 0.75, rough(p, (0.012, 0.03, 0.012), 3, 122))
    return (c * (1 + 0.35 * scuff))[..., None] * vec(1, 0.97, 0.94)


def grain(p):
    return 0.0005 * noise(p, 0.0040, 123) - 0.0012 * step(0.35, 0.8, rough(p, (0.010, 0.05, 0.010), 2, 124))


def quilting(p):
    """Seams that hold the padding of a jerkin."""
    round_ = np.arctan2(p[..., 0], -p[..., 2]) * 0.16
    line = np.abs((round_ / 0.034) % 1 - 0.5) * 2
    lace = np.exp(-(((np.abs(p[..., 0]) - 0.010) / 0.004) ** 2)) * (p[..., 2] < 0) * (np.abs((p[..., 1] / 0.030) % 1 - 0.5) < 0.22)
    open_ = np.exp(-((p[..., 0] / 0.0035) ** 2)) * (p[..., 2] < 0)
    return -0.0050 * step(0.72, 1.0, line) + grain(p) + 0.002 * lace - 0.006 * open_


def rings(p):
    """Rows of interlinked rings, as a height."""
    q = mirrored(p)
    a = of_arm(q)
    arm = (a[..., 1] < -0.06) & (np.linalg.norm(a[..., [0, 2]], axis=-1) < 0.12)
    round_ = np.where(arm, np.arctan2(a[..., 0], a[..., 2]) * 0.065, np.arctan2(p[..., 0], p[..., 2]) * 0.19)
    high = np.where(arm, a[..., 1], p[..., 1])
    size = 0.0125
    v = high / (size * 0.62)
    u = round_ / size + 0.5 * (np.floor(v) % 2)
    x, y = (u % 1 - 0.5) * 2, (v % 1 - 0.5) * 2 * 0.72
    far = np.sqrt(x * x + y * y)
    return np.exp(-(((far - 0.62) / 0.26) ** 2))


def hair_color(p):
    q = p - HEAD
    s = strands(q, 0.7, 1.0) * 0.6 + 0.5 * strands(q * 1.9, 0.7, 1.0, 84)
    return np.repeat((0.62 * (1 + 0.55 * s))[..., None], 3, -1)


def iron_color(p):
    c = 0.70 * (1 + 0.25 * rough(p, 0.03, 4, 130))
    rust = step(0.35, 0.9, rough(p, 0.04, 4, 131))
    return c[..., None] * (1 - rust[..., None] * vec(0.25, 0.50, 0.65))


def iron_bump(p):
    return 0.0008 * rough(p, 0.018, 3, 132)


FLAT = lambda p: np.zeros(p.shape[:-1], np.float32)
SKIN, CLOTH, HAIR, LEATHER, METAL, HOSE, EYES, FUR, GOLD, DARK, BONE = range(11)
LINKS = lambda p: 0.0016 * rings(p)
LINK_COLOR = lambda p: (0.12 + 0.50 * rings(p) * (1 + 0.3 * rough(p, 0.05, 3, 133)))[..., None] * vec(1, 0.98, 0.95)
BODY = ((-0.60, 0.0, -0.36), (0.60, 1.58, 0.36))
SKULL = (tuple(HEAD - vec(0.13, 0.23, 0.15)), tuple(HEAD + vec(0.13, 0.13, 0.17)))

# name: shape, bump, colour, roughness, metal, paint, box, cell, triangles, sharpness of the texture
PARTS = {
    "head": (head, lambda p: 0.0002 * noise(p, 0.0030, 102) + 0.00035 * rough(p, 0.008, 2, 103), skin_color, 0.58, 0, SKIN, (tuple(HEAD - vec(0.11, 0.185, 0.13)), SKULL[1]), 0.0020, 3000, 2.6),
    "eyes": (None, FLAT, eye_color, 0.12, 0, EYES, None, 0, 0, 5.0),
    "brows": (brows, lambda p: strands(p - HEAD, 3, 0.0008), hair_color, 0.8, 0, HAIR, SKULL, 0.0016, 120, 1.5),
    "hair_short": (hair_short, lambda p: strands((p - HEAD) * 1.7, 1, 0.0022, 86), hair_color, 0.62, 0, HAIR, SKULL, 0.0035, 900, 1.3),
    "hair_long": (hair_long, lambda p: strands((p - HEAD) * 1.7, 0.4, 0.0022, 86), hair_color, 0.62, 0, HAIR, (tuple(HEAD - vec(0.15, 0.26, 0.15)), SKULL[1]), 0.0038, 1300, 1.2),
    "hair_woman": (hair_woman, lambda p: strands((p - HEAD) * 1.7, 1.6, 0.0020, 86), hair_color, 0.58, 0, HAIR, (tuple(HEAD - vec(0.13, 0.42, 0.15)), SKULL[1]), 0.0036, 1400, 1.2),
    "beard_short": (beard_short, lambda p: strands((p - HEAD) * 2, 0, 0.0012, 88), hair_color, 0.75, 0, HAIR, SKULL, 0.0026, 900, 1.3),
    "beard_long": (beard_long, lambda p: strands((p - HEAD) * 2, 0, 0.0018, 88), hair_color, 0.75, 0, HAIR, (tuple(HEAD - vec(0.13, 0.26, 0.15)), SKULL[1]), 0.0030, 1000, 1.3),
    "hood": (hood, weave, cloth_color, 0.92, 0, DARK, ((-0.31, 1.28, -0.22), (0.31, 1.83, 0.22)), 0.0055, 1500, 1.0),
    "kerchief": (kerchief, weave, cloth_color, 0.92, 0, DARK, (tuple(HEAD - vec(0.13, 0.20, 0.13)), SKULL[1]), 0.0036, 800, 1.0),
    "skull": (skull, bone_bump, bone_color, 0.78, 0, BONE, (tuple(HEAD - vec(0.11, 0.135, 0.13)), SKULL[1]), 0.0021, 2600, 1.6),
    "bones": (bones, bone_bump, bone_color, 0.80, 0, BONE, BODY, 0.0044, 7600, 0.62),
    "helm": (helm, iron_bump, iron_color, 0.42, 0.85, METAL, SKULL, 0.0022, 1200, 1.3),
    "coif": (coif, LINKS, LINK_COLOR, 0.60, 0.8, METAL, ((-0.27, 1.32, -0.20), (0.27, 1.83, 0.22)), 0.0050, 1200, 1.5),
    "hand": (None, lambda p: 0.0003 * rough(p, 0.006, 2, 104), lambda p: 0.80 * (1 + 0.09 * rough(p, 0.015, 3, 105))[..., None] * vec(1, 0.95, 0.93), 0.62, 0, SKIN, None, 0, 1100, 1.5),
    "tunic": (tunic, weave, lambda p: cloth_color(p, 0, 0.63), 0.93, 0, CLOTH, BODY, 0.0075, 2600, 0.85),
    "gown": (gown, weave, lambda p: cloth_color(p, 1, 0.05), 0.93, 0, CLOTH, BODY, 0.0075, 2800, 0.75),
    "robe": (robe, weave, lambda p: cloth_color(p, 2, 0.05), 0.94, 0, CLOTH, BODY, 0.0075, 2600, 0.72),
    "mantle": (mantle, weave, lambda p: cloth_color(p, 3), 0.94, 0, DARK, BODY, 0.0065, 900, 0.85),
    "noble": (noble, weave, lambda p: cloth_color(p, 4), 0.80, 0, CLOTH, BODY, 0.0075, 2600, 0.75),
    "collar": (collar, lambda p: 0.0030 * rough(p, (0.010, 0.022, 0.010), 2, 72), lambda p: 0.62 * (1 + 0.6 * rough(p, (0.010, 0.026, 0.010), 3, 73))[..., None] * vec(1, 1, 1), 0.95, 0, FUR, BODY, 0.0060, 900, 0.9),
    "trim": (band(noble, 0.290, 0.335, 0.0035), iron_bump, iron_color, 0.45, 0.7, GOLD, BODY, 0.0060, 420, 0.7),
    "chain": (chain, FLAT, iron_color, 0.35, 0.9, GOLD, ((-0.18, 1.15, -0.25), (0.18, 1.50, 0.0)), 0.0026, 460, 0.8),
    "mail": (mail, LINKS, LINK_COLOR, 0.60, 0.8, METAL, BODY, 0.0075, 2300, 1.45),
    "undersleeves": (undersleeves, weave, cloth_color, 0.93, 0, CLOTH, BODY, 0.0060, 700, 0.8),
    "jerkin": (jerkin, quilting, hide_color, 0.72, 0, LEATHER, BODY, 0.0065, 1200, 1.1),
    "apron": (apron, grain, hide_color, 0.70, 0, LEATHER, BODY, 0.0055, 800, 0.9),
    "belt": (belt, grain, hide_color, 0.62, 0, LEATHER, BODY, 0.0038, 700, 1.0),
    "buckle": (buckle, iron_bump, iron_color, 0.40, 0.85, METAL, ((-0.05, 1.0, -0.18), (0.05, 1.08, -0.11)), 0.0018, 160, 1.0),
    "bracers": (bracers, lambda p: grain(p) - 0.002 * (np.abs((p[..., 1] / 0.022) % 1 - 0.5) > 0.42), hide_color, 0.65, 0, LEATHER, BODY, 0.0045, 500, 0.9),
    "hose": (hose, weave, cloth_color, 0.93, 0, HOSE, ((-0.24, 0.20, -0.15), (0.24, 0.93, 0.15)), 0.0060, 900, 0.7),
    "boots": (boots, grain, lambda p: hide_color(p) * (1 - 0.45 * step(0.16, 0.0, p[..., 1] + 0.04 * rough(p, 0.03, 2, 125))[..., None]), 0.68, 0, LEATHER, ((-0.20, -0.02, -0.24), (0.20, 0.38, 0.14)), 0.0042, 1400, 1.0),
    "feet": (feet, lambda p: 0.0003 * rough(p, 0.006, 2, 104), lambda p: 0.74 * (1 + 0.14 * rough(p, 0.02, 3, 105))[..., None] * vec(1, 0.93, 0.90), 0.65, 0, SKIN, ((-0.20, -0.02, -0.20), (0.20, 0.50, 0.12)), 0.0036, 1200, 0.8),
}


# ---------------------------------------------------------------- making


def eyes():
    """Two balls, looking ahead. Returns points and faces."""
    rows, cols = 9, 14
    a, b = np.linspace(0.0, 1.9, rows), np.linspace(0, math.tau, cols, endpoint=False)
    ball = [(0, 0, -1)] + [(math.sin(t) * math.cos(u), math.sin(t) * math.sin(u), -math.cos(t)) for t in a[1:] for u in b]
    faces = [(0, 1 + (j + 1) % cols, 1 + j) for j in range(cols)]
    for i in range(rows - 2):
        for j in range(cols):
            k, m = 1 + i * cols, (j + 1) % cols
            faces += [(k + j, k + m, k + cols + m), (k + j, k + cols + m, k + cols + j)]
    ball = np.array(ball, np.float32) * EYE_SIZE
    points = np.concatenate([HEAD + vec(*EYE) + ball, HEAD + vec(*EYE) * LEFT + ball])
    faces = np.array(faces)
    return points, np.concatenate([faces, faces + len(ball)])


def eye_shape(p):
    return np.linalg.norm(mirrored(p - HEAD) - vec(*EYE), axis=-1) - EYE_SIZE


def hand_shape(p):
    """The right hand where it is on the body."""
    return hand((p - WRIST) @ OUT)


SHAPES = {name: part[0] for name, part in PARTS.items()} | {"eyes": eye_shape, "hand": hand_shape}
LEVELS = (1.0, 0.28, 0.085)
SIZE = 2048
# `beasts.py` uses all of this too, with its own parts and bones.
FILES = "people"


def build(names):
    """One mesh of every part, with its points moved exactly onto the shape."""

    def sculpt(name):
        shape, *_, box, cell, _, _ = PARTS[name]
        if name == "eyes":
            return eyes()
        else:
            if name == "hand":
                corner = np.array([(x, y, z) for x in (-0.09, 0.05) for y in (-0.17, 0.05) for z in (-0.08, 0.08)]) @ OUT.T + WRIST
                shape, box, cell = hand_shape, (corner.min(0), corner.max(0)), 0.0022
            return mesh_of(shape, *box, cell)

    with ThreadPoolExecutor(6) as pool:
        sculpted = dict(zip(names, pool.map(sculpt, names)))
    made = {}
    for name in names:
        triangles = PARTS[name][-2]
        body = thing(name, *sculpted[name])
        triangulate(body)
        if name != "eyes":
            simplify(body, triangles)
            triangulate(body)
        at = from_blender(coordinates(body)).astype(np.float32)
        if name != "eyes":
            for _ in range(3):
                n = slope(SHAPES[name], at, 0.003)
                at = at - n * np.clip(SHAPES[name](at), -0.004, 0.004)[:, None]
            body.data.vertices.foreach_set("co", to_blender(at).astype(np.float32).ravel())
        turn_out(body, SHAPES[name])
        made[name] = body
        print(f"SHAPED {name}: {len(body.data.polygons)} triangles")
    return made


def triangulate(body):
    import bmesh

    bm = bmesh.new()
    bm.from_mesh(body.data)
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bm.to_mesh(body.data)
    bm.free()


def coordinates(body):
    p = np.empty(len(body.data.vertices) * 3, np.float32)
    body.data.vertices.foreach_get("co", p)
    return p.reshape(-1, 3)


def corners(body):
    """Which point each corner of each triangle is."""
    v = np.empty(len(body.data.loops), np.int32)
    body.data.loops.foreach_get("vertex_index", v)
    return v.reshape(-1, 3)


def turn_out(body, shape):
    p, f = from_blender(coordinates(body)).astype(np.float32), corners(body)
    normal = np.cross(p[f[:, 1]] - p[f[:, 0]], p[f[:, 2]] - p[f[:, 0]])
    if (normal * slope(shape, p[f].mean(1), 0.003)).sum() < 0:
        body.data.flip_normals()


def unwrap(made):
    """Lays all parts out on one picture."""
    bpy.ops.object.select_all(action="DESELECT")
    for body in made.values():
        body.data.uv_layers.new(name="UVMap")
        body.select_set(True)
        bpy.context.view_layer.objects.active = body
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(70), island_margin=0.0, scale_to_bounds=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    for name, body in made.items():
        # As many dots for each metre as the part deserves.
        uv = get_uv(body)
        p, f = coordinates(body), corners(body)
        area = np.linalg.norm(np.cross(p[f[:, 1]] - p[f[:, 0]], p[f[:, 2]] - p[f[:, 0]]), axis=1).sum()
        t = uv.reshape(-1, 3, 2)
        a, b = t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]
        flat = np.abs(a[:, 0] * b[:, 1] - a[:, 1] * b[:, 0]).sum()
        body.data.uv_layers[0].data.foreach_set("uv", (uv * math.sqrt(area / flat) * PARTS[name][-1] * 0.2).astype(np.float32).ravel())
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(rotate=True, scale=True, margin_method="FRACTION", margin=0.0022, shape_method="CONCAVE")
    bpy.ops.object.mode_set(mode="OBJECT")


def get_uv(body):
    uv = np.empty(len(body.data.loops) * 2, np.float32)
    body.data.uv_layers[0].data.foreach_get("uv", uv)
    return uv.reshape(-1, 2)


def dressed(body, shape):
    """Everything about each corner: point, normal, tangent and place on the picture."""
    mesh = body.data
    p = from_blender(coordinates(body)).astype(np.float32)
    n = slope(shape, p, 0.004 if body.name.split(".")[0] not in ("head", "eyes", "brows", "hand", "skull", "bones") else 0.0012)
    # The shape doesn't know about sides that are left out.
    f = corners(body)
    flat = np.zeros_like(p)
    face_n = np.cross(p[f[:, 1]] - p[f[:, 0]], p[f[:, 2]] - p[f[:, 0]])
    for i in range(3):
        np.add.at(flat, f[:, i], face_n)
    flat /= np.maximum(np.linalg.norm(flat, axis=1, keepdims=True), 1e-12)
    n = np.where(((n * flat).sum(1) < 0.4)[:, None], flat, n)
    mesh.normals_split_custom_set_from_vertices(to_blender(n).tolist())
    mesh.calc_tangents()
    count = len(mesh.loops)
    t, s = np.empty(count * 3, np.float32), np.empty(count, np.float32)
    mesh.loops.foreach_get("tangent", t)
    mesh.loops.foreach_get("bitangent_sign", s)
    v = f.ravel()
    return p[v], n[v], np.c_[from_blender(t.reshape(-1, 3)), s], get_uv(body)


def paint(made):
    """Works out both pictures from the shapes themselves."""
    color = np.zeros((SIZE, SIZE, 4), np.float32)
    normal = np.zeros((SIZE, SIZE, 4), np.float32)
    normal[..., :3] = (0.5, 0.5, 1.0)
    # Where the game's material looks for them: roughness in green, metal in blue.
    rough_ = np.ones((SIZE, SIZE, 4), np.float32)
    known = np.zeros((SIZE, SIZE), bool)
    ready = {name: dressed(body, SHAPES[name]) for name, body in made.items()}

    def one(name):
        shape, (_, bump, tint, dull, metal) = SHAPES[name], PARTS[name][:5]
        p, n, t, uv = ready[name]
        # Ears and fingers are thin, and must not end up on their other side.
        reach = 0.002 if name in ("head", "hand", "feet", "skull", "bones") else 0.006
        dots, where, share = [], [], []
        tri = (uv * SIZE - 0.5).reshape(-1, 3, 2)
        for i, (a, b, c) in enumerate(tri):
            x0, y0 = np.floor(np.minimum(np.minimum(a, b), c) - 0.7).astype(int)
            x1, y1 = np.ceil(np.maximum(np.maximum(a, b), c) + 0.7).astype(int)
            gx, gy = np.meshgrid(np.arange(x0, x1 + 1), np.arange(y0, y1 + 1))
            area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
            if abs(area) < 1e-9:
                continue
            v = ((gx - a[0]) * (c[1] - a[1]) - (gy - a[1]) * (c[0] - a[0])) / area
            w = ((b[0] - a[0]) * (gy - a[1]) - (b[1] - a[1]) * (gx - a[0])) / area
            slack = 0.75 * max(np.ptp(tri[i, :, 0]), np.ptp(tri[i, :, 1])) / abs(area)
            ok = (v > -slack) & (w > -slack) & (v + w < 1 + slack)
            k = int(ok.sum())
            if k:
                dots.append(np.stack([gy[ok], gx[ok]], -1))
                where.append(np.full(k, i))
                share.append(np.stack([1 - v[ok] - w[ok], v[ok], w[ok]], -1))
        dots, where, share = np.concatenate(dots), np.concatenate(where), np.concatenate(share).astype(np.float32)
        fine = (dots >= 0).all(1) & (dots < SIZE).all(1)
        dots, where, share = dots[fine], where[fine], share[fine]
        # Dots well inside a triangle win over those that hang over an edge.
        order = np.argsort(share.min(1), kind="stable")
        dots, where, share = dots[order], where[order], share[order]
        for i in range(0, len(dots), 400_000):
            j = where[i : i + 400_000, None] * 3 + np.arange(3)
            s = share[i : i + 400_000, :, None]
            P, N, T = (p[j] * s).sum(1), (n[j] * s).sum(1), (t[j] * s).sum(1)
            for _ in range(3):
                P = P - N * np.clip(shape(P), -reach, reach)[:, None]
            real = lambda q: shape(q) - bump(q)
            true = slope(real, P, 0.0011 if name in ("head", "hand", "brows", "eyes") else 0.0018)
            away = (true * N).sum(1) < 0.15
            true[away] = N[away]
            B = np.cross(N, T[:, :3]) * np.sign(T[:, 3:])
            flat = np.stack([(true * T[:, :3]).sum(1), (true * B).sum(1), (true * N).sum(1)], -1)
            flat /= np.linalg.norm(flat, axis=1, keepdims=True)
            # Light has a hard time getting into folds and corners.
            size = 0.35 if name in ("head", "eyes", "hand", "brows", "skull", "bones") else 1.0
            shade = np.ones(len(P), np.float32)
            for k, far in enumerate((0.006, 0.014, 0.030, 0.060)):
                far *= size
                shade -= np.clip((far - shape(P + true * far)) / far, 0, 1) * (0.34, 0.26, 0.20, 0.14)[k]
            shade = np.clip(shade, 0.12, 1) ** 1.15
            at = tuple(dots[i : i + 400_000].T)
            color[at] = np.c_[np.clip(tint(P), 0, 1) * shade[:, None], np.full(len(P), 1.0)]
            normal[at] = np.c_[flat * 0.5 + 0.5, np.ones(len(P))]
            rough_[at] = (1, dull, metal, 1)
            known[at] = True
        print(f"PAINTED {name}: {len(dots)} dots")
    # Numpy lets go of Python while it works, so this uses all processors.
    with ThreadPoolExecutor(6) as pool:
        list(pool.map(one, made))
    # Grow the edges, so that nothing shines through from between the pieces.
    print(f"The picture is {known.mean() * 100:.0f}% full")
    for _ in range(10):
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
            there = np.roll(known, (dy, dx), (0, 1)) & ~known
            for layer in (color, normal, rough_):
                layer[there] = np.roll(layer, (dy, dx), (0, 1))[there]
            known |= there
    color[~known] = (0.4, 0.38, 0.35, 1)
    write(FILES + "_color", color, True)
    write(FILES + "_normal", normal, False)
    write(FILES + "_rough", rough_[2::4, 2::4], False)


def write(name, pixels, srgb):
    if srgb:
        rgb = np.clip(pixels[..., :3], 0, 1)
        pixels = np.concatenate([np.where(rgb < 0.0031308, rgb * 12.92, 1.055 * rgb ** (1 / 2.4) - 0.055), pixels[..., 3:]], -1)
    image = bpy.data.images.new(name, len(pixels), len(pixels), alpha=True, float_buffer=False)
    image.alpha_mode = "CHANNEL_PACKED"
    image.colorspace_settings.name = "Non-Color"
    image.pixels.foreach_set(np.clip(pixels, 0, 1).astype(np.float32).ravel())
    image.file_format = "PNG"
    image.filepath_raw = os.path.join(ROOT, "assets/textures", name + ".png")
    image.save()


ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def export(made):
    """Writes assets/people.bin, which `src/body.rs` reads. Little endian."""
    import struct

    out = bytearray(b"PPL1")
    out += struct.pack("<II", len(BONES), len(made))
    for _, parent, at in BONES:
        out += struct.pack("<i3f", parent, *at)
    for name, body in made.items():
        out += packed(name, body)
    path = os.path.join(ROOT, "assets/people.bin")
    with open(path, "wb") as f:
        f.write(out)
    print(f"MADE people.bin: {len(out) // 1024} KB")


def packed(name, body):
    """One part in all its versions, as it is written to a file."""
    import struct

    out = bytearray(struct.pack("<16sII", name.encode(), PARTS[name][5], len(LEVELS)))
    for level in LEVELS:
        less = body
        if level < 1:
            less = body.copy()
            less.data = body.data.copy()
            bpy.context.scene.collection.objects.link(less)
            simplify(less, max(24, int(len(body.data.polygons) * level)))
            triangulate(less)
        p, n, t, uv = dressed(less, SHAPES[name])
        w = weights(p)
        best = np.argsort(-w, 1)[:, :4]
        share = np.take_along_axis(w, best, 1)
        share = np.round(share / share.sum(1, keepdims=True) * 255)
        share[:, 0] += 255 - share.sum(1)
        faces = np.arange(len(p)).reshape(-1, 3)
        if name == "hand":
            # The left one is the same, seen in a mirror.
            turn = {8: 5, 9: 6, 10: 7}
            flip = vec(-1, 1, 1)
            p, n = np.concatenate([p, p * flip]), np.concatenate([n, n * flip])
            t = np.concatenate([t, t * vec(-1, 1, 1, -1)])
            uv = np.concatenate([uv, uv])
            best = np.concatenate([best, np.vectorize(lambda b: turn.get(b, b))(best)])
            share = np.concatenate([share, share])
            faces = np.concatenate([faces, faces[:, ::-1] + len(faces) * 3])
        all_ = np.c_[p, n, t, uv[:, 0], 1 - uv[:, 1]].astype("<f4")
        mix = np.c_[best, share].astype(np.uint8)
        both_ = np.c_[np.round(all_, 5).view(np.uint8).reshape(len(all_), -1), mix]
        _, first, same = np.unique(both_, axis=0, return_index=True, return_inverse=True)
        index = same.ravel()[faces.ravel()]
        out += struct.pack("<II", len(first), len(index))
        out += all_[first].tobytes() + mix[first].tobytes() + index.astype("<u4").tobytes()
        if less is not body:
            bpy.data.objects.remove(less)
    return out


TINTS = {SKIN: (0.62, 0.40, 0.29), CLOTH: (0.16, 0.09, 0.05), HAIR: (0.10, 0.05, 0.025), LEATHER: (0.16, 0.09, 0.05), METAL: (0.42, 0.42, 0.43),
         HOSE: (0.10, 0.09, 0.08), EYES: (1, 1, 1), FUR: (0.2, 0.13, 0.08), GOLD: (0.7, 0.45, 0.12), DARK: (0.09, 0.10, 0.06), BONE: (0.5, 0.45, 0.34)}
OUTFITS = {
    "villager": "head eyes brows hair_short beard_short hand tunic belt buckle hose boots",
    "woman": "head eyes brows hair_woman hand gown belt buckle boots",
    "bandit": "head eyes brows hood beard_long hand tunic jerkin bracers belt buckle hose boots",
    "guard": "head eyes brows helm coif hand mail undersleeves bracers belt buckle hose boots",
    "priest": "head eyes brows hair_long beard_long hand robe mantle boots",
    "noble": "head eyes brows hair_long hand noble collar trim chain belt buckle hose boots",
    "pirate": "head eyes brows kerchief beard_short hand tunic belt buckle hose feet",
    "bones": "skull bones",
    "dead_guard": "skull bones helm mail belt buckle",
    "smith": "head eyes brows beard_short hand tunic apron hose feet",
}


def preview(made, folder):
    for name, body in made.items():
        dull, metal, tint = PARTS[name][3:6]
        mat = bpy.data.materials.new(name)
        mat.use_nodes = True
        nodes, links = mat.node_tree.nodes, mat.node_tree.links
        skin = nodes["Principled BSDF"]
        skin.inputs["Roughness"].default_value, skin.inputs["Metallic"].default_value = dull, metal
        for kind in ("color", "normal"):
            tex = nodes.new("ShaderNodeTexImage")
            tex.image = bpy.data.images.load(os.path.join(ROOT, f"assets/textures/people_{kind}.png"), check_existing=True)
            tex.image.colorspace_settings.name = "sRGB" if kind == "color" else "Non-Color"
            if kind == "color":
                times = nodes.new("ShaderNodeVectorMath")
                times.operation = "MULTIPLY"
                times.inputs[1].default_value = np.array(TINTS[tint]) * (1 if tint == EYES else 1.35)
                links.new(tex.outputs[0], times.inputs[0])
                links.new(times.outputs[0], skin.inputs["Base Color"])
            else:
                turn = nodes.new("ShaderNodeNormalMap")
                links.new(tex.outputs[0], turn.inputs["Color"])
                links.new(turn.outputs[0], skin.inputs["Normal"])
        body.data.materials.append(mat)
    other = made["hand"].copy()
    other.scale = (-1, 1, 1)
    bpy.context.scene.collection.objects.link(other)
    for name, parts in OUTFITS.items():
        shown = [made[p] for p in parts.split() if p in made] + [other] * ("hand" in parts)
        picture(f"{folder}/{name}.png", shown, vec(0, 0.92, 0), vec(1.6, 1.35, -3.6), 62, (560, 900))
        picture(f"{folder}/{name}-face.png", shown, HEAD + vec(0, -0.05, 0), HEAD + vec(0.38, 0.03, -0.75), 62, (560, 560))
    picture(f"{folder}/back.png", [made[p] for p in OUTFITS["woman"].split()] + [other], vec(0, 0.92, 0), vec(-1.6, 1.35, 3.6), 62, (560, 900))


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    bpy.ops.wm.read_factory_settings(use_empty=True)
    everything = build(list(PARTS))
    unwrap(everything)
    paint(everything)
    export(everything)
    if "--preview" in args:
        os.makedirs(args[args.index("--preview") + 1], exist_ok=True)
        preview(everything, args[args.index("--preview") + 1])
