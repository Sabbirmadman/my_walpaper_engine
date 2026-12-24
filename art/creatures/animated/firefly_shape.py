"""Shape and paint of a male Genji firefly (Nipponoluciola cruciata, until 2022 Luciola cruciata) as formulas, in millimetres.
firefly.py builds the model from it. Faces -Y, z up, x > 0 is its left side, the ground is z = 0. Only numpy."""
import numpy as np

from dragonfly_shape import ball, bump, curve, oval, ramp

tau = 2 * np.pi

# ---- neck shield: a thin plate with a sharp rim, over the back of the head


def shield(s, t):
    y = -6.62 + 3.12 * s
    w = curve(s, [0, .03, .10, .25, .5, .8, .95, 1], [.15, .72, 1.18, 1.60, 1.88, 2.08, 2.16, 2.08])
    h = curve(s, [0, .06, .2, .5, .8, 1], [.06, .28, .58, .88, .98, .86])
    cx, cz = oval(t, 2)
    top = cz > 0
    r = np.abs(cz)
    up = h * r ** 1.25 * (1 - .13 * bump(cx, 0, .07) * ramp(s, .1, .3)) + .09 * bump(np.abs(cx), .93, .06) * ramp(s, .05, .2)
    up = up + .05 * bump(np.abs(cx), .5, .16) * bump(s, .62, .16) - .06 * bump(s, .93, .03) * r
    z = 2.62 + .10 * s + np.where(top, up, -.10 * r + .30 * h * r ** 2)
    return np.stack([w * cx, y + .28 * np.abs(cx) ** 3 * ramp(s, .6, 1), z], -1)


# ---- wing covers

COVER = 10.75


def cover(s, v, inside=False):
    """The left one. v from the seam in the middle (0) to its lower edge (1)."""
    W = curve(s, [0, .02, .06, .14, .5, .78, .90, .96, .99, 1], [1.25, 1.62, 1.95, 2.20, 2.36, 2.24, 1.78, 1.22, .62, .12])
    H = curve(s, [0, .03, .10, .25, .6, .84, .94, .985, 1], [.55, .86, 1.10, 1.30, 1.27, 1.00, .68, .36, .12])
    base = 2.36 - .22 * ramp(s, .5, 1)
    a = np.radians(90 - 104 * v)
    c, z = np.cos(a), np.sin(a)
    c, z = np.abs(c) ** (2 / 2.5), np.sign(z) * np.abs(z) ** (2 / 2.5)
    if inside:
        return np.stack([.02 + np.maximum(W - .15, .02) * c, -3.72 + .06 + (COVER - .12) * s, base + np.maximum(H - .13, .02) * z], -1)
    lift = np.zeros(np.broadcast(s, v).shape)
    for at, high in ((.30, .035), (.52, .045), (.74, .030)):         # low ribs along it
        lift = lift + high * bump(v, at, .035) * ramp(s, .04, .2) * (1 - ramp(s, .72, .93))
    lift = lift + .045 * bump(v, .035, .022) + .06 * bump(v, .93, .035) - .05 * bump(v, .86, .03)
    lift = lift + .07 * bump(s, .07, .05) * bump(v, .60, .16)       # shoulder
    return np.stack([.02 + (W + lift) * c, -3.72 + COVER * s, base + (H + lift) * z], -1)


# ---- body

LONG = np.array([1.0, 1.0, 1.0, 1.0, 1.05, 1.20, 1.05, .55])
RINGS = np.concatenate([[0], np.cumsum(LONG)])
WAIST = -1.25
LAMP = (5, 7)               # these rings carry the light, below


def ring(s):
    y = s * RINGS[-1]
    i = np.clip(np.searchsorted(RINGS, y, 'right') - 1, 0, 7)
    return i, (y - RINGS[i]) / LONG[i]


def middle(y):
    return 2.30 - .16 * np.clip((y - WAIST) / RINGS[-1], 0, 1.1) ** 1.7


def belly(s, t):
    """t = 0 below, 1/4 left, 1/2 on top"""
    y = s * RINGS[-1]
    i, q = ring(s)
    w = curve(s, [0, .05, .2, .45, .7, .85, .94, .985, 1], [1.2, 1.62, 1.86, 1.93, 1.82, 1.55, 1.05, .5, .08])
    down = curve(s, [0, .1, .4, .75, .9, 1], [.55, .70, .74, .64, .42, .05])
    up = curve(s, [0, .1, .4, .75, .9, 1], [.45, .55, .56, .48, .32, .05])
    fold = 1 + .035 * ramp(q, .1, .85) - .05 * bump(q * LONG[i], 0, .07) * (i > 0)
    cx, cz = oval(t, 2.3)
    side = bump(np.abs(cx), 1, .22)
    corner = 1 + .045 * side * ramp(q, .55, .97) * (i > 0) * (i < 7)
    return np.stack([w * fold * corner * cx, WAIST + y + .10 * side * ramp(q, .6, 1) * (i < 7), middle(WAIST + y) + np.where(cz > 0, up, down) * fold * cz], -1)


def chest(s, t):
    y = -4.35 + 4.2 * s
    w = curve(s, [0, .08, .3, .6, .85, 1], [.7, 1.35, 1.80, 1.92, 1.75, 1.3])
    down = curve(s, [0, .08, .3, .55, .8, 1], [.4, .78, 1.05, 1.12, .95, .55])
    cx, cz = oval(t, 2.4)
    r = 1 - .05 * bump(s, .42, .018) * (cz < .3) - .04 * bump(cx, 0, .05) * (cz < 0) + .05 * bump(s, .22, .1) * bump(np.abs(cx), .45, .2) * (cz < 0) \
        + .05 * bump(s, .62, .12) * bump(np.abs(cx), .45, .2) * (cz < 0)
    return np.stack([w * cx * r, y, 2.25 + np.where(cz > 0, .72, down) * cz * r], -1)


# ---- head

HEAD = np.array([0, -6.72, 2.28])
EYE, EYE_R = np.array([.84, -6.96, 2.34]), np.array([.70, .76, .81])


def neck(s, t):
    r = curve(s, [0, .3, .6, .8, 1], [.62, .80, .95, 1.12, 1.0]) * (1 + .035 * np.sin(s * 40) * (s > .1) * (s < .8))
    cx, cz = oval(t, 2.1)
    return np.stack([1.12 * r * cx, -6.25 + 2.5 * s, 2.22 + .82 * r * cz], -1)


def skull(s, t):
    d = ball(s, t, (0, 0, 1))
    x, y, z = d[..., 0], d[..., 1], d[..., 2]
    front = np.clip(-y, 0, 1)
    out = 1 + .16 * bump(z, -.35, .25) * front * bump(x, 0, .5) - .06 * bump(z, .12, .10) * bump(x, 0, .35) * front - .05 * bump(z, -.08, .035) * front * bump(x, 0, .55)
    return HEAD + np.stack([1.02 * x, 1.0 * out * y, .84 * z], -1)


def eye(s, t):
    d = ball(s, t, (1, -.55, 0))
    d = np.sign(d) * np.abs(d) ** .96
    p = EYE + d * EYE_R
    x = p[..., 0]
    return np.stack([.30 + .5 * (x - .30 + np.sqrt((x - .30) ** 2 + .02)), p[..., 1], p[..., 2]], -1)


# ---- legs: hip, knee, ankle, end of the foot

LEGS = [np.array(q, float) for q in (
    [(.62, -3.75, 1.50), (2.10, -4.95, 1.98), (2.95, -6.35, .36), (3.45, -7.70, .10)],
    [(.78, -2.35, 1.42), (2.85, -2.15, 1.98), (4.00, -1.15, .36), (4.95, -.15, .10)],
    [(.70, -.75, 1.42), (2.75, .75, 1.98), (3.65, 2.95, .36), (4.35, 4.40, .10)])]
KNEE, ANKLE = .40, .74


def leg(n, s, t):
    J = LEGS[n]
    at = np.array([0, KNEE, ANKLE, 1])
    take = lambda q: np.stack([np.interp(q, at, J[:, i]) for i in range(3)], -1)
    c = sum(take(np.clip(s + e, 0, 1)) for e in (-.014, 0, .014)) / 3
    d = sum(take(np.clip(s + e, 0, 1) + .004) - take(np.clip(s + e, 0, 1) - .004) for e in (-.02, -.01, 0, .01, .02))
    d = d / np.linalg.norm(d, axis=-1, keepdims=True)
    flat = np.cross(J[1] - J[0], J[2] - J[1])
    side = np.cross(d, flat / np.linalg.norm(flat))
    side /= np.linalg.norm(side, axis=-1, keepdims=True)
    other = np.cross(d, side)
    r = curve(s, [0, .03, .08, .20, .34, KNEE - .02, KNEE + .015, .46, .60, .71, ANKLE, 1], [.10, .22, .25, .29, .23, .19, .15, .145, .16, .175, .11, .09])
    q = np.clip((s - ANKLE) / (1 - ANKLE), 0, 1) * 5              # five links of the foot, the fourth a broad pad
    k = np.minimum(q.astype(int), 4)
    f = q - k
    link = np.array([.115, .11, .115, .175, .075])[k] * (.62 + .50 * np.sin(np.pi * np.clip(f * .8 + .1, 0, 1)))
    r = np.where(s > ANKLE, link, r)
    a = tau * t
    wide = np.where(s > ANKLE, 1.12, .92)
    return c + r[..., None] * (np.cos(a)[..., None] * side + (wide * np.sin(a))[..., None] * other)


def hip(n, s, t):
    way = np.array([-.5, .1, .8])
    return LEGS[n][0] + way * .14 + ball(s, t, way) * [.40, .46, .42]


# ---- feelers: eleven links, about 6 mm

FEELER = np.array([(.30, -7.52, 2.62), (.72, -8.45, 3.05), (1.62, -9.95, 3.45), (2.70, -11.35, 3.40), (3.75, -12.50, 3.00)])


def feeler(s, t):
    k = np.linspace(0, 1, len(FEELER))
    at = lambda q: np.stack([curve(np.clip(q, 0, 1), k, FEELER[:, i]) for i in range(3)], -1)
    d = at(s + .02) - at(s - .02)
    d /= np.linalg.norm(d, axis=-1, keepdims=True)
    e = np.cross(d, [0, 0, 1.])
    e /= np.linalg.norm(e, axis=-1, keepdims=True)
    q = np.clip(s, 0, 1) * 11
    i = np.minimum(q.astype(int), 10)
    f = q - i
    size = np.array([.125, .085] + [.10] * 7 + [.088, .078])[i]
    r = size * (.52 + .55 * f ** .7 * (1 - ramp(f, .86, 1.0) * .55))
    r = np.where(s > .995, .01, r)
    a = tau * t
    return at(s) + r[..., None] * (np.cos(a)[..., None] * e + .82 * np.sin(a)[..., None] * np.cross(e, d))


# ---- flying wing. u runs outwards in mm, b backwards; spread flat. At CREASE its end folds back under it

CREASE, SPREAD = 7.1, 11.3
ROOT = np.array([1.50, -2.95, 3.33])


def edges(u):
    a = u / SPREAD
    f = curve(a, [0, .06, .3, .63, .85, 1], [-.10, -.24, -.30, -.18, .10, .60])
    r = curve(a, [0, .04, .14, .3, .5, .63, .8, .92, 1], [.55, 1.55, 3.05, 3.70, 3.62, 3.30, 2.80, 2.30, 1.7])
    end = (1 - np.clip((a - .80) / .20, 0, 1) ** 2.2) ** (1 / 2.2)
    return 1.35 + (f - 1.35) * end, 1.35 + (r - 1.35) * end


def flat_wing(u, v):
    f, r = edges(u)
    b = f + (r - f) * v
    keep = 1 - ramp(u, CREASE - 2.4, CREASE - .1) + ramp(u, CREASE + .1, CREASE + 2)
    return np.stack([u, b, -.045 * u - .075 * (b - 1.7) ** 2 * keep], -1)


# ---- paint. Every painter returns colour, height in mm and roughness


def srgb(*c):
    return np.array(c, float)


def mix(a, b, w):
    w = np.asarray(w)[..., None] if np.ndim(w) else w
    return a * (1 - w) + b * w


def soft(a, sy, sx):
    """Gaussian blur of a picture that repeats at its edges."""
    y, x = np.fft.fftfreq(a.shape[0])[:, None], np.fft.rfftfreq(a.shape[1])[None]
    return np.fft.irfft2(np.fft.rfft2(a) * np.exp(-2 * np.pi ** 2 * ((sy * y) ** 2 + (sx * x) ** 2)), a.shape)


class Grain:
    """Clouds whose size is given in mm, so that they come out round and equal on every part."""
    def __init__(self, shape, du, dv, seed):
        self.shape, self.du, self.dv, self.seed = shape, float(np.median(du)), float(np.median(dv)), seed

    def __call__(self, mm, stretch=1.0):
        self.seed += 1
        n = soft(np.random.default_rng(self.seed).standard_normal(self.shape), max(mm / self.dv, .35), max(mm * stretch / self.du, .35))
        return n / n.std()


BLACK, INK = srgb(.115, .100, .105), srgb(.20, .165, .165)
ROSE, CORAL, PEACH = srgb(.90, .27, .25), srgb(.97, .42, .30), srgb(1.0, .62, .46)
CREAM, BARK = srgb(1.0, .97, .80), srgb(.24, .165, .125)


def paint_shield(s, t, p, g):
    cx, cz = oval(t, 2)
    a, b, c = g(.45), g(.11), g(.028)
    x = np.abs(cx)
    col = mix(CORAL, ROSE, np.clip(.45 + .28 * a + .35 * bump(x, .45, .25), 0, 1))
    col = mix(col, PEACH, np.clip(ramp(x, .80, .97) * .75 + .14 * b * ramp(x, .5, .8), 0, 1))
    wob = .020 * a + .012 * b
    # the dark cross that gives it its name: a stripe down the middle, widened in front of the middle
    stripe = 1 - ramp(x + wob, .085 + .05 * bump(s, .08, .12) + .045 * ramp(s, .82, 1), .150 + .05 * bump(s, .08, .12) + .045 * ramp(s, .82, 1))
    arms = (1 - ramp(np.abs(s - .47 - .10 * x + wob), .055 * (1 - x), .125 * (1 - .8 * x))) * (1 - ramp(x + wob, .30, .46))
    dark = np.maximum(stripe, arms) * (cz > 0)
    col = mix(col, BLACK, dark * .95)
    edge = np.maximum(1 - ramp(s, .0, .035), ramp(s, .972, .995)) * (cz > 0)
    col = mix(col, INK, edge * .7)
    under = cz < 0
    col = np.where(under[..., None], mix(CORAL, PEACH, np.clip(.4 + .25 * a, 0, 1)) * .92, col)
    pits = ramp(g(.032), 1.3, 2.4)
    col = col * (1 - .10 * pits[..., None]) * (1 + .025 * c[..., None])
    return col, .0035 * b + .0012 * c - .006 * pits, np.clip(.36 + .04 * b + .10 * pits - .04 * dark, .25, .8)


def paint_cover(s, v, p, g):
    a, b, c = g(.6, 2.5), g(.10, 1.6), g(.024)
    col = mix(BLACK, INK, np.clip(.30 + .22 * a, 0, 1))
    rib = sum(bump(v, at, .030) for at in (.30, .52, .74)) * ramp(s, .04, .2) * (1 - ramp(s, .72, .93))
    col = mix(col, srgb(.31, .255, .25), np.clip(rib * .45 + .5 * bump(v, .035, .02) + .45 * bump(v, .94, .035), 0, .7))
    # short golden down lies on it in fine strokes
    down = ramp(g(.016, 5.0), .9, 2.0)
    col = mix(col, srgb(.42, .36, .31), down * .22)
    pits = ramp(g(.030), 1.2, 2.3)
    col = col * (1 - .25 * pits[..., None]) * (1 + .04 * c[..., None])
    return col, .0045 * b + .002 * down - .009 * pits + .0012 * c, np.clip(.37 + .05 * b + .10 * pits + .05 * down, .28, .8)


def lamp(s, t):
    """Where the light is: 0 to 1. Two whole rings below, up to near their side edges."""
    i, q = ring(s)
    x = np.abs(np.where(t > .5, t - 1, t))                       # 0 below, 1/4 at the sides
    mm = q * LONG[i]
    on = (i >= LAMP[0]) & (i < LAMP[1])
    gap = np.minimum(mm, LONG[i] - mm)
    return on * ramp(gap, .015, .085) * (1 - ramp(x + .02 * np.sin(s * 90), .168, .205))


def paint_belly(s, t, p, g):
    i, q = ring(s)
    mm = q * LONG[i]
    cx, cz = oval(t, 2.3)
    a, b, c = g(.4), g(.09), g(.024)
    col = mix(BARK, BLACK, np.clip(.35 + .25 * a + .3 * (cz > 0), 0, 1))
    col = mix(col, srgb(.62, .40, .27), np.clip(ramp(mm, LONG[i] - .16, LONG[i] - .05) * .70 + .45 * bump(np.abs(cx), 1, .12), 0, .85))
    light = lamp(s, t)
    glow = mix(CREAM, srgb(.97, .92, .62), np.clip(.35 + .25 * a + .15 * b, 0, 1))
    col = mix(col, glow, light)
    end = (i == 7) * (cz < .2)
    col = mix(col, CORAL * .9, end * .75)
    seam = bump(mm, .02, .035) * (i > 0)
    col = col * (1 - .45 * seam[..., None]) * (1 + .03 * c[..., None])
    cells = ramp(np.abs(g(.050)), 0, .5)                         # the lamp is made of tiny grains
    height = .008 * b + .003 * c - .05 * seam + .006 * cells * light
    return col, height, np.clip(.48 + .05 * b - .12 * light, .25, .8)


def paint_plain(base, other, rough, mm=.12, bumps=.006):
    def fn(s, t, p, g):
        a, b, c = g(mm * 3), g(mm), g(.024)
        return mix(base, other, np.clip(.4 + .25 * a + .12 * b, 0, 1)) * (1 + .04 * c[..., None]), bumps * b + .002 * c, np.clip(rough + .04 * b, .2, .85)
    return fn


def paint_eye(s, t, p, g):
    """Rows of six-sided facets, too small to count but they break up the shine."""
    q = (p - EYE) / EYE_R
    size = .034
    y, x = np.arctan2(q[..., 2], np.hypot(q[..., 0], q[..., 1])) / size, np.arctan2(q[..., 1], q[..., 0]) * np.sqrt(np.clip(1 - q[..., 2] ** 2, .05, 1)) / size
    best = np.full(x.shape, 9.)
    for ox, oy in ((0, 0), (.5, np.sqrt(3) / 2)):
        u, w = (x - ox + .5) % 1 - .5, (y - oy + np.sqrt(3) / 2) % np.sqrt(3) - np.sqrt(3) / 2
        best = np.minimum(best, np.hypot(u, w))
    a = g(.25)
    col = mix(srgb(.085, .070, .075), srgb(.20, .115, .095), np.clip(.35 + .2 * a + .4 * ramp(q[..., 2], .1, .9), 0, 1))
    return col * (1 - .25 * ramp(best, .38, .56)[..., None]), -.010 * best ** 2, np.clip(.20 + .12 * ramp(best, .4, .56), 0, 1)


def paint_leg(s, t, p, g):
    b, c = g(.08), g(.02)
    col = mix(BLACK, INK, np.clip(.4 + .25 * b, 0, 1))
    col = mix(col, srgb(.52, .29, .19), np.clip(1 - ramp(s, .02, .22), 0, 1) * .75)
    col = mix(col, srgb(.42, .28, .21), ramp(s, ANKLE, ANKLE + .05) * .35)
    return col * (1 + .05 * c[..., None]), .006 * b + .003 * c, np.clip(.45 + .05 * b, .3, .7)


VEINS = [   # each: places (part of the length, part of the width), half its thickness in mm
    ([(0, .02), (.3, .015), (.63, .02), (.97, .03)], .085), ([(0, .10), (.25, .055), (.60, .05)], .055),
    ([(0, .20), (.25, .14), (.63, .13), (.80, .20), (.93, .42)], .060), ([(.30, .145), (.46, .27), (.66, .37), (.86, .62)], .034),
    ([(0, .34), (.20, .36), (.45, .52), (.66, .66), (.80, .90)], .044), ([(.22, .37), (.34, .56), (.46, .80), (.52, .99)], .032),
    ([(.02, .48), (.14, .52), (.26, .72), (.34, .99)], .034), ([(.03, .62), (.11, .72), (.17, .99)], .028),
    ([(.44, .10), (.46, .27)], .026), ([(.33, .30), (.36, .44)], .024), ([(.55, .33), (.57, .59)], .022)]


def paint_wing(u, v, width):
    """Colour, how solid it is, height, roughness; for a grid over the spread wing."""
    a = u / SPREAD
    ink = np.zeros(u.shape)
    for places, thick in VEINS:
        q = np.array(places)
        fine = np.stack([np.linspace(q[0, 0], q[-1, 0], 90)] * 2, 1)
        fine[:, 1] = curve(fine[:, 0], q[:, 0], q[:, 1])
        row = np.interp(a, fine[:, 0], fine[:, 1])
        slope = np.interp(a, fine[:, 0], np.gradient(fine[:, 1], fine[:, 0])) * width / SPREAD
        far = np.abs(v - row) * width / np.sqrt(1 + slope ** 2)
        inside = ramp(a, q[0, 0] - .004, q[0, 0] + .004) * (1 - ramp(a, q[-1, 0] - .01, q[-1, 0] + .01))
        ink = np.maximum(ink, (1 - ramp(far, thick * .6, thick * 1.35)) * inside)
    n = soft(np.random.default_rng(4).standard_normal(u.shape), 26, 34)
    fine = soft(np.random.default_rng(5).standard_normal(u.shape), 1.2, 1.2)
    n, fine = n / n.std(), fine / fine.std()
    dusk = np.clip(.40 + .16 * n + .25 * (1 - ramp(v, 0, .3)) + .15 * ramp(a, .7, 1), 0, 1)
    col = mix(mix(srgb(.52, .44, .39), srgb(.34, .27, .25), dusk), srgb(.15, .11, .10), ink)
    alpha = np.maximum(.30 + .14 * dusk + .02 * fine, ink * .95)
    return col, alpha, .035 * ink + .004 * fine + .010 * n, np.clip(.34 + .35 * ink, 0, 1)
